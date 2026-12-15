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
}

pub async fn remux(
    AxumState(state): AxumState<State>,
    Path(id): Path<i64>,
    Query(p): Query<RemuxParams>,
) -> ApiResult<Response> {
    let (path, _) = located(&state, id).await?;
    let body = Body::from_stream(media::remux(&path, p.t.max(0.0), p.a)?);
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
    Ok(())
}
