//! Subtitles are normalised to plain timed cues on the server, so every
//! client draws them itself and can show two tracks at once.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Cue {
    /// Start and end, in seconds.
    pub s: f64,
    pub e: f64,
    pub t: String,
}

#[derive(Serialize)]
pub struct Track {
    /// `x<n>` for a file next to the video, `e<stream index>` for an embedded stream.
    pub id: String,
    pub lang: Option<String>,
    pub title: Option<String>,
    pub format: String,
    pub external: bool,
    /// Image formats (PGS, VobSub) cannot be turned into text cues.
    pub text: bool,
}

const SIDECAR_EXTS: [&str; 4] = ["srt", "vtt", "ass", "ssa"];
const TEXT_CODECS: [&str; 6] = ["subrip", "ass", "ssa", "mov_text", "webvtt", "text"];

/// Subtitle files sitting next to the video: `<video stem>.<lang>[.<flag>].<ext>`.
pub fn sidecars(video: &Path) -> Vec<(std::path::PathBuf, Option<String>)> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().and_then(|s| s.to_str())) else {
        return Vec::new();
    };
    let mut found: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let ext = path.extension()?.to_str()?.to_ascii_lowercase();
            let name = path.file_stem()?.to_str()?.to_owned();
            if !SIDECAR_EXTS.contains(&ext.as_str()) || !name.starts_with(stem) {
                return None;
            }
            let lang = name[stem.len()..]
                .split('.')
                .find(|part| !part.is_empty())
                .map(str::to_ascii_lowercase);
            Some((path, lang))
        })
        .collect();
    found.sort();
    found
}

pub fn tracks(video: &Path, probe: &serde_json::Value) -> Vec<Track> {
    let external = sidecars(video).into_iter().enumerate().map(|(n, (path, lang))| Track {
        id: format!("x{n}"),
        lang,
        title: None,
        format: path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase(),
        external: true,
        text: true,
    });
    let embedded = probe["streams"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["codec_type"] == "subtitle")
        .map(|s| {
            let codec = s["codec_name"].as_str().unwrap_or_default();
            Track {
                id: format!("e{}", s["index"]),
                lang: s["tags"]["language"].as_str().map(str::to_owned),
                title: s["tags"]["title"].as_str().map(str::to_owned),
                format: codec.to_owned(),
                external: false,
                text: TEXT_CODECS.contains(&codec),
            }
        });
    external.chain(embedded).collect()
}

/// Reads one track as cues. ffmpeg converts everything to SubRip first.
pub async fn cues(video: &Path, track_id: &str) -> anyhow::Result<Vec<Cue>> {
    let (kind, n) = track_id.split_at(1);
    let n: usize = n.parse()?;
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin"]);
    match kind {
        "x" => {
            let (path, _) = sidecars(video)
                .into_iter()
                .nth(n)
                .ok_or_else(|| anyhow::anyhow!("no such subtitle file"))?;
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("srt")) {
                return Ok(parse_srt(&decode(&tokio::fs::read(path).await?)));
            }
            cmd.arg("-i").arg(path);
        }
        "e" => {
            cmd.arg("-i").arg(video).args(["-map", &format!("0:{n}")]);
        }
        _ => anyhow::bail!("bad track id"),
    }
    let out = cmd.args(["-f", "srt", "-"]).output().await?;
    anyhow::ensure!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    Ok(parse_srt(&decode(&out.stdout)))
}

/// UTF-8 when valid, otherwise Latin-1, the usual encoding of old French and Italian files.
fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

pub fn parse_srt(text: &str) -> Vec<Cue> {
    let text = text.replace("\r\n", "\n");
    let mut cues: Vec<Cue> = text
        .split("\n\n")
        .filter_map(|block| {
            let mut lines = block.lines().skip_while(|l| !l.contains("-->"));
            let (start, end) = lines.next()?.split_once("-->")?;
            let t = clean(&lines.collect::<Vec<_>>().join("\n"));
            (!t.is_empty()).then_some(Cue {
                s: timestamp(start)?,
                e: timestamp(end)?,
                t,
            })
        })
        .collect();
    cues.sort_by(|a, b| a.s.total_cmp(&b.s));
    cues
}

/// `00:01:02,500` (or with a dot) to seconds. Ignores trailing position hints.
fn timestamp(raw: &str) -> Option<f64> {
    let raw = raw.split_whitespace().next()?.replace(',', ".");
    let mut total = 0.0;
    for part in raw.split(':') {
        total = total * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(total)
}

/// Drops markup: `<i>…</i>`, `<font …>` and ASS overrides like `{\an8}`.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut closing = None;
    for c in text.chars() {
        match (closing, c) {
            (Some(end), c) if c == end => closing = None,
            (Some(_), _) => {}
            (None, '<') => closing = Some('>'),
            (None, '{') => closing = Some('}'),
            (None, c) => out.push(c),
        }
    }
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_srt_with_markup_and_crlf() {
        let srt = "1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Bonjour</i>\r\n{\\an8}tout le monde\r\n\r\n2\r\n01:02:03.250 --> 01:02:04.000 X1:10\r\nFin\r\n";
        assert_eq!(
            parse_srt(srt),
            vec![
                Cue {
                    s: 1.5,
                    e: 3.0,
                    t: "Bonjour\ntout le monde".into()
                },
                Cue {
                    s: 3723.25,
                    e: 3724.0,
                    t: "Fin".into()
                },
            ]
        );
    }

    #[test]
    fn falls_back_to_latin1() {
        assert_eq!(decode(&[0xE9, b't', 0xE9]), "été");
    }
}
