//! Playing a video file, whether it belongs to a film or an episode.

use std::path::PathBuf;

use axum::{
    body::Body,
    extract::{Path, Query, Request, State as AxumState},
    http::header,
    response::{IntoResponse, Response},
    Extension, Json,
};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::Semaphore;

use crate::{
    api::serve_file,
    auth::User,
    error::{ApiResult, AppError},
    media, subtitles, State,
};

/// Where a video's file is, plus its cached ffprobe output (probed on first use).
async fn located(state: &State, id: i64) -> ApiResult<(PathBuf, Value)> {
    let found = state
        .db
        .call(move |conn| {
            conn.query_row("SELECT path, probe FROM videos WHERE id = ?1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })
            .optional()
        })
        .await?;
    let (path, cached) = found.ok_or(AppError::NotFound)?;
    let path = PathBuf::from(path);
    // A probe kept from before chapters were read is taken again.
    let fresh = |probe: &Value| probe.get("chapters").is_some();
    if let Some(probe) = cached
        .and_then(|p| serde_json::from_str::<Value>(&p).ok())
        .filter(fresh)
    {
        return Ok((path, probe));
    }
    let probe = media::probe(&path).await?;
    let stored = probe.to_string();
    state
        .db
        .call(move |conn| conn.execute("UPDATE videos SET probe = ?1 WHERE id = ?2", (stored, id)))
        .await?;
    Ok((path, probe))
}

/// How this file can be played, and where this user left off.
/// Slow the first time: the file has to be probed.
pub async fn media(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let (path, probe) = located(&state, id).await?;
    let playback = media::playback(&path, &probe);
    let position = state
        .db
        .call(move |conn| {
            conn.query_row(
                "SELECT position_s FROM progress WHERE user_id = ?1 AND video_id = ?2",
                (user.id, id),
                |r| r.get::<_, f64>(0),
            )
            .optional()
        })
        .await?
        .unwrap_or(0.0);
    // Resume, unless barely started or nearly finished.
    let resume_at = if position > 30.0 && position < playback.duration * 0.95 {
        position
    } else {
        0.0
    };
    let audio = json!(media::audio_tracks(&probe));
    let skips = json!(media::skips(&probe));
    let subtitles = tokio::task::spawn_blocking(move || subtitles::tracks(&path, &probe)).await?;
    Ok(Json(
        json!({ "playback": playback, "audio": audio, "subtitles": subtitles, "skips": skips, "resumeAt": resume_at }),
    ))
}

pub async fn stream(AxumState(state): AxumState<State>, Path(id): Path<i64>, req: Request) -> ApiResult<Response> {
    let (path, _) = located(&state, id).await?;
    serve_file(&path, req, "private, max-age=0").await
}

#[derive(Deserialize)]
pub struct RemuxParams {
    #[serde(default)]
    t: f64,
    #[serde(default)]
    a: usize,
    /// Set by a player that can decode this track as it is: the audio is then copied.
    #[serde(default)]
    keep: bool,
}

pub async fn remux(
    AxumState(state): AxumState<State>,
    Path(id): Path<i64>,
    Query(p): Query<RemuxParams>,
) -> ApiResult<Response> {
    let (path, probe) = located(&state, id).await?;
    let body = Body::from_stream(media::remux(&path, &probe, p.t.max(0.0), p.a, p.keep)?);
    Ok((
        [(header::CONTENT_TYPE, "video/mp4"), (header::CACHE_CONTROL, "no-store")],
        body,
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct StillParams {
    t: f64,
}

/// Stills are ten seconds apart: close enough to find a scene, few enough to keep.
const STILL_STEP: f64 = 10.0;

/// One file's stills are cut ahead at a time: the server is a small machine.
static CUTTING: Semaphore = Semaphore::const_new(1);

/// Cuts all the stills of a video that is being watched, once, in the background, so the
/// time bar has them before it is asked. If another video is being cut, this one waits for
/// its next progress report.
fn cut_stills_ahead(state: &State, id: i64) {
    let dir = state.cfg.data.join("stills");
    let done = dir.join(format!("{id}.done"));
    if done.exists() {
        return;
    }
    let Ok(turn) = CUTTING.try_acquire() else {
        return;
    };
    let state = state.clone();
    tokio::spawn(async move {
        let _turn = turn;
        let work = dir.join(format!("{id}.part"));
        let cut = async {
            let (path, _) = located(&state, id)
                .await
                .map_err(|_| anyhow::anyhow!("video {id} is gone"))?;
            tokio::fs::create_dir_all(&work).await?;
            let cut = media::stills(&path, STILL_STEP, &work).await;
            // Whatever was cut is kept, under the names the time bar asks for.
            let mut made = tokio::fs::read_dir(&work).await?;
            while let Some(entry) = made.next_entry().await? {
                let name = entry.file_name();
                let slot = name
                    .to_str()
                    .and_then(|n| n.strip_suffix(".jpg"))
                    .and_then(|n| n.parse::<u32>().ok());
                if let Some(slot) = slot {
                    let at = f64::from(slot) * STILL_STEP;
                    tokio::fs::rename(entry.path(), dir.join(format!("{id}-{at:.0}.jpg"))).await?;
                }
            }
            cut
        };
        if let Err(e) = cut.await {
            tracing::warn!("stills of video {id} not cut ahead: {e:#}");
        }
        // Marked done either way: a file that fails once would fail on every progress report.
        tokio::fs::remove_dir_all(&work).await.ok();
        tokio::fs::write(&done, b"").await.ok();
    });
}

/// The picture shown when the pointer is over the time bar. Cut on first ask, then kept.
pub async fn still(
    AxumState(state): AxumState<State>,
    Path(id): Path<i64>,
    Query(p): Query<StillParams>,
    req: Request,
) -> ApiResult<Response> {
    if !p.t.is_finite() || p.t < 0.0 {
        return Err(AppError::BadRequest("bad time"));
    }
    let at = (p.t / STILL_STEP).floor() * STILL_STEP;
    let cached = state.cfg.data.join("stills").join(format!("{id}-{at:.0}.jpg"));
    if !cached.exists() {
        let (path, _) = located(&state, id).await?;
        let _turn = state.stills.acquire().await?;
        // Someone else may have cut it while this request waited.
        if !cached.exists() {
            media::still(&path, at, &cached).await?;
        }
    }
    serve_file(&cached, req, "private, max-age=604800").await
}

pub async fn subtitle_cues(
    AxumState(state): AxumState<State>,
    Path((id, track)): Path<(i64, String)>,
) -> ApiResult<Response> {
    if !track.chars().all(|c| c.is_ascii_alphanumeric()) || track.len() < 2 {
        return Err(AppError::BadRequest("bad track id"));
    }
    let (path, _) = located(&state, id).await?;
    let cached = state.cfg.data.join("subs").join(format!("{id}-{track}.json"));
    let body = match tokio::fs::read(&cached).await {
        Ok(body) => body,
        Err(_) => {
            let body = serde_json::to_vec(&subtitles::cues(&path, &track).await?)?;
            tokio::fs::write(&cached, &body).await?;
            body
        }
    };
    Ok(([(header::CONTENT_TYPE, "application/json")], body).into_response())
}

#[derive(Deserialize)]
pub struct Progress {
    position: f64,
    duration: f64,
}

pub async fn save_progress(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Path(id): Path<i64>,
    Json(p): Json<Progress>,
) -> ApiResult<()> {
    if !(p.position.is_finite() && p.duration.is_finite() && p.duration > 0.0) {
        return Err(AppError::BadRequest("position and duration must be numbers"));
    }
    state
        .db
        .call(move |conn| {
            conn.execute(
                "INSERT INTO progress (user_id, video_id, position_s, duration_s) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(user_id, video_id)
                 DO UPDATE SET position_s = ?3, duration_s = ?4, updated_at = datetime('now')",
                (user.id, id, p.position, p.duration),
            )
        })
        .await?;
    cut_stills_ahead(&state, id);
    Ok(())
}
