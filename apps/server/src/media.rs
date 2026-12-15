//! Probing files and deciding how a browser can play them.

use std::{
    path::Path,
    pin::Pin,
    process::Stdio,
    task::{Context, Poll},
};

use bytes::Bytes;
use futures_core::Stream;
use serde::Serialize;
use serde_json::Value;
use tokio::process::{Child, ChildStdout, Command};
use tokio_util::io::ReaderStream;

pub async fn probe(path: &Path) -> anyhow::Result<Value> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-print_format", "json", "-show_streams", "-show_format"])
        .arg(path)
        .output()
        .await?;
    anyhow::ensure!(
        out.status.success(),
        "ffprobe: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}

#[derive(Serialize)]
pub struct AudioTrack {
    /// Position among the audio streams, as `-map 0:a:<n>` wants it.
    pub n: usize,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub codec: String,
    pub channels: Option<u64>,
}

pub fn audio_tracks(probe: &Value) -> Vec<AudioTrack> {
    streams(probe, "audio")
        .enumerate()
        .map(|(n, s)| AudioTrack {
            n,
            lang: s["tags"]["language"].as_str().map(str::to_owned),
            title: s["tags"]["title"].as_str().map(str::to_owned),
            codec: s["codec_name"].as_str().unwrap_or_default().to_owned(),
            channels: s["channels"].as_u64(),
        })
        .collect()
}

fn streams<'a>(probe: &'a Value, kind: &'a str) -> impl Iterator<Item = &'a Value> {
    probe["streams"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |s| s["codec_type"] == kind)
}

#[derive(Serialize)]
pub struct Playback {
    /// `direct`: the file as it is. `remux`: video copied, audio re-encoded on the fly.
    pub mode: &'static str,
    pub reason: Option<String>,
    pub duration: f64,
}

const BROWSER_VIDEO: [&str; 4] = ["h264", "vp8", "vp9", "av1"];
const BROWSER_AUDIO: [&str; 5] = ["aac", "mp3", "opus", "vorbis", "flac"];

/// Video is never re-encoded: the server is a small machine.
pub fn playback(path: &Path, probe: &Value) -> Playback {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let video = streams(probe, "video")
        .next()
        .and_then(|s| s["codec_name"].as_str())
        .unwrap_or_default();
    let audio = streams(probe, "audio")
        .next()
        .and_then(|s| s["codec_name"].as_str())
        .unwrap_or_default();
    let reason = if !["mp4", "m4v", "webm"].contains(&ext.as_str()) {
        Some(format!("{ext} container"))
    } else if !BROWSER_AUDIO.contains(&audio) {
        Some(format!("{audio} audio"))
    } else if !BROWSER_VIDEO.contains(&video) {
        Some(format!("{video} video"))
    } else {
        None
    };
    Playback {
        mode: if reason.is_some() { "remux" } else { "direct" },
        reason,
        duration: probe["format"]["duration"]
            .as_str()
            .and_then(|d| d.parse().ok())
            .unwrap_or(0.0),
    }
}

/// Fragmented MP4 from `start` seconds: video copied, one audio track as stereo AAC.
pub fn remux(path: &Path, start: f64, audio: usize) -> anyhow::Result<RemuxStream> {
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-ss", &format!("{start:.3}"), "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-map", &format!("0:a:{audio}"), "-c:v", "copy"])
        .args(["-c:a", "aac", "-ac", "2", "-b:a", "192k"])
        .args([
            "-movflags",
            "frag_keyframe+empty_moov+default_base_moof",
            "-f",
            "mp4",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("ffmpeg has no stdout"))?;
    Ok(RemuxStream {
        stdout: ReaderStream::new(stdout),
        _child: child,
    })
}

/// Owns the ffmpeg process: dropping the response body kills it.
pub struct RemuxStream {
    stdout: ReaderStream<ChildStdout>,
    _child: Child,
}

impl Stream for RemuxStream {
    type Item = std::io::Result<Bytes>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.stdout).poll_next(cx)
    }
}
