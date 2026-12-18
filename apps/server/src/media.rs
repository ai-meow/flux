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

use crate::lang;

pub async fn probe(path: &Path) -> anyhow::Result<Value> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-print_format", "json"])
        .args(["-show_streams", "-show_format", "-show_chapters"])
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
    /// The language heard, as two letters. A track that does not say is taken to be in the film's own.
    pub spoken: Option<&'static str>,
    /// The first track in the film's own language.
    pub original: bool,
}

/// `original` is the language the film was made in, as two letters.
pub fn audio_tracks(probe: &Value, original: Option<&'static str>) -> Vec<AudioTrack> {
    let mut tracks: Vec<AudioTrack> = streams(probe, "audio")
        .enumerate()
        .map(|(n, s)| AudioTrack {
            n,
            spoken: s["tags"]["language"].as_str().and_then(lang::code).or(original),
            original: false,
            lang: s["tags"]["language"].as_str().map(str::to_owned),
            title: s["tags"]["title"].as_str().map(str::to_owned),
            codec: s["codec_name"].as_str().unwrap_or_default().to_owned(),
            channels: s["channels"].as_u64(),
        })
        .collect();
    if let Some(track) = tracks
        .iter_mut()
        .find(|track| original.is_some() && track.spoken == original)
    {
        track.original = true;
    }
    tracks
}

/// The codec of the `n`th stream of a kind.
pub fn codec<'a>(probe: &'a Value, kind: &'a str, n: usize) -> Option<&'a str> {
    streams(probe, kind).nth(n).and_then(|s| s["codec_name"].as_str())
}

fn streams<'a>(probe: &'a Value, kind: &'a str) -> impl Iterator<Item = &'a Value> {
    probe["streams"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |s| s["codec_type"] == kind)
}

/// A stretch the viewer may want to jump over, taken from the file's own chapters.
#[derive(Serialize)]
pub struct Skip {
    /// `recap`, `intro` or `credits`
    pub kind: &'static str,
    pub start: f64,
    pub end: f64,
}

/// Only chapters that say what they are count: "Chapter 3" or "Scene 2" tell nothing.
pub fn skips(probe: &Value) -> Vec<Skip> {
    let seconds = |v: &Value| v.as_str().and_then(|s| s.parse::<f64>().ok());
    let chapters = probe["chapters"].as_array().into_iter().flatten();
    chapters
        .filter_map(|chapter| {
            let title = chapter["tags"]["title"].as_str()?.trim().to_ascii_lowercase();
            let kind = match title.as_str() {
                "recap" | "previously" | "previously on" => "recap",
                "intro" | "opening" | "opening credits" | "op" | "title sequence" => "intro",
                "credits" | "end credits" | "ending" | "outro" | "ed" => "credits",
                _ => return None,
            };
            Some(Skip {
                kind,
                start: seconds(&chapter["start_time"])?,
                end: seconds(&chapter["end_time"])?,
            })
        })
        .collect()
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

/// Audio that fits in MP4 as it is. Whether the player can decode it is the player's call.
pub const MP4_AUDIO: [&str; 3] = ["aac", "ac3", "eac3"];

/// Fragmented MP4 from `start` seconds: video copied, one audio track with it.
/// The audio becomes stereo AAC, which plays everywhere, unless the player asked for the
/// original (`keep_audio`) and MP4 can hold it: copying costs nothing and starts sooner.
pub fn remux(path: &Path, probe: &Value, start: f64, audio: usize, keep_audio: bool) -> anyhow::Result<RemuxStream> {
    let codec = |kind, n| codec(probe, kind, n);
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-ss", &format!("{start:.3}"), "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-map", &format!("0:a:{audio}"), "-c:v", "copy"]);
    if codec("video", 0) == Some("hevc") {
        // Apple players only take HEVC under this name.
        cmd.args(["-tag:v", "hvc1"]);
    }
    // The header of a fragmented file is written before any sound, except for AC-3 and
    // E-AC-3, whose description is only known from their first packets: it waits for them.
    let header = if keep_audio && codec("audio", audio).is_some_and(|c| MP4_AUDIO.contains(&c)) {
        cmd.args(["-c:a", "copy"]);
        "delay_moov"
    } else {
        cmd.args(["-c:a", "aac", "-ac", "2", "-b:a", "192k"]);
        "empty_moov"
    };
    let mut child = cmd
        .args(["-movflags", &format!("frag_keyframe+{header}+default_base_moof")])
        .args(["-f", "mp4", "pipe:1"])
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

/// Cuts the transparent margins off a logo, in place. Many are drawn in the middle
/// of a wider canvas, which would leave them misaligned with the text under them.
pub async fn trim_logo(path: &Path) -> anyhow::Result<()> {
    // The bounding box of everything that is not (almost) transparent.
    let found = Command::new("ffmpeg")
        .args(["-hide_banner", "-i"])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "alphaextract,bbox=min_val=24",
            "-f",
            "null",
            "-",
        ])
        .output()
        .await?;
    let log = String::from_utf8_lossy(&found.stderr);
    let Some(crop) = log.split_whitespace().rev().find(|word| word.starts_with("crop=")) else {
        return Ok(()); // No alpha channel, or nothing but transparency.
    };
    let trimmed = path.with_extension("trim");
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", crop, "-c:v", "png", "-f", "image2"])
        .arg(&trimmed)
        .output()
        .await?;
    anyhow::ensure!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    tokio::fs::rename(&trimmed, path).await?;
    Ok(())
}

/// One small still from around `at` seconds, for the preview over the time bar.
/// Only the nearest keyframe is decoded, so a still costs a fraction of a second.
pub async fn still(path: &Path, at: f64, dest: &Path) -> anyhow::Result<()> {
    let partial = dest.with_extension("part");
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-y", "-skip_frame", "nokey"])
        .args(["-ss", &format!("{at:.0}"), "-i"])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=320:-2",
            "-q:v",
            "6",
            "-c:v",
            "mjpeg",
            "-f",
            "image2",
        ])
        .arg(&partial)
        .kill_on_drop(true)
        .output()
        .await?;
    anyhow::ensure!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    tokio::fs::rename(&partial, dest).await?;
    Ok(())
}

/// Every still of a file in one pass, into `dir` as `<n>.jpg` for the ten seconds from `n * step`.
/// Only keyframes are decoded, on one thread and at the lowest priority: for a two-hour film this
/// takes about as long as fifty stills cut one by one.
pub async fn stills(path: &Path, step: f64, dir: &Path) -> anyhow::Result<()> {
    let out = Command::new("nice")
        .args(["-n", "19", "ffmpeg", "-v", "error", "-nostdin", "-threads", "1"])
        .args(["-skip_frame", "nokey", "-i"])
        .arg(path)
        // The film itself, not a cover image attached to the file.
        .args(["-map", "0:V:0", "-filter_threads", "1"])
        .args(["-vf", &format!("fps=1/{step}:start_time=0:round=down,scale=320:-2")])
        // Each picture is numbered by its place in time, so a gap stays a gap.
        .args(["-fps_mode", "passthrough", "-frame_pts", "1"])
        .args(["-q:v", "6", "-c:v", "mjpeg", "-f", "image2"])
        .arg(dir.join("%d.jpg"))
        .kill_on_drop(true)
        .output()
        .await?;
    anyhow::ensure!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::skips;

    #[test]
    fn only_named_chapters_can_be_skipped() {
        let probe = json!({ "chapters": [
            { "start_time": "0.000000", "end_time": "95.500000", "tags": { "title": "Recap" } },
            { "start_time": "95.500000", "end_time": "400.000000", "tags": { "title": "Scene 1" } },
            { "start_time": "400.000000", "end_time": "492.000000", "tags": { "title": " Intro " } },
            { "start_time": "3300.000000", "end_time": "3400.000000", "tags": { "title": "Credits" } },
            { "start_time": "3400.000000", "end_time": "3410.000000" },
        ]});
        let found: Vec<_> = skips(&probe).into_iter().map(|s| (s.kind, s.start, s.end)).collect();
        assert_eq!(
            found,
            [
                ("recap", 0.0, 95.5),
                ("intro", 400.0, 492.0),
                ("credits", 3300.0, 3400.0)
            ]
        );
        assert!(skips(&json!({})).is_empty());
    }
}
