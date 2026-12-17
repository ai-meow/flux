//! Keeps Flux's library in step with Radarr (films) and Sonarr (shows), and
//! holds what both share: how to call them and how a video file is recorded.

use rusqlite::{named_params, Transaction};
use serde::Deserialize;
use serde_json::Value;

use crate::{radarr, sonarr, State};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrImage {
    pub cover_type: String,
    pub remote_url: Option<String>,
}

/// A file as Radarr and Sonarr both describe it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrFile {
    pub path: String,
    pub size: Option<i64>,
    #[serde(default)]
    pub media_info: Value,
}

pub fn image<'a>(images: &'a [ArrImage], kind: &str) -> Option<&'a str> {
    images.iter().find(|i| i.cover_type == kind)?.remote_url.as_deref()
}

pub fn non_empty(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|s| !s.is_empty())
}

pub async fn arr_get(state: &State, url: &str, key: &str, path: &str) -> anyhow::Result<reqwest::Response> {
    Ok(state
        .http
        .get(format!("{url}/api/v3/{path}"))
        .header("X-Api-Key", key)
        .send()
        .await?
        .error_for_status()?)
}

/// Records a video file and returns its id. A file that changed loses its cached probe.
pub fn upsert_video(tx: &Transaction, file: &ArrFile) -> rusqlite::Result<i64> {
    let info = |key: &str| {
        file.media_info
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    tx.query_row(
        "INSERT INTO videos (path, size, resolution, video_codec, audio_codec, audio_channels)
         VALUES (:path, :size, :resolution, :vcodec, :acodec, :channels)
         ON CONFLICT(path) DO UPDATE SET
            probe = CASE WHEN size IS :size THEN probe END,
            size=:size, resolution=:resolution, video_codec=:vcodec, audio_codec=:acodec, audio_channels=:channels
         RETURNING id",
        named_params! {
            ":path": file.path,
            ":size": file.size,
            ":resolution": info("resolution"),
            ":vcodec": info("videoCodec"),
            ":acodec": info("audioCodec"),
            ":channels": file.media_info.get("audioChannels").and_then(Value::as_f64),
        },
        |r| r.get(0),
    )
}

/// One full pass over whatever is set up. Returns a line for the log.
pub async fn sync(state: &State) -> anyhow::Result<String> {
    let settings = state.settings();
    let mut report = Vec::new();
    if !settings.radarr_url.is_empty() && !settings.radarr_key.is_empty() {
        report.push(format!("{} films", radarr::sync_movies(state).await?));
        report.push(format!("{} new cast lists", radarr::sync_credits(state).await?));
        report.push(format!("{} new logos", radarr::sync_logos(state).await?));
        report.push(format!(
            "{} new recommendation lists",
            radarr::sync_similar(state).await?
        ));
    }
    if !settings.sonarr_url.is_empty() && !settings.sonarr_key.is_empty() {
        let (shows, episodes) = sonarr::sync_shows(state).await?;
        report.push(format!("{shows} shows, {episodes} episodes"));
    }
    anyhow::ensure!(!report.is_empty(), "neither Radarr nor Sonarr is set up yet");
    // Files no film or episode points to any more; their progress goes with them.
    state
        .db
        .call(|conn| {
            conn.execute(
                "DELETE FROM videos WHERE id NOT IN (SELECT video_id FROM movies)
                                      AND id NOT IN (SELECT video_id FROM episodes)",
                [],
            )
        })
        .await?;
    Ok(report.join(", "))
}
