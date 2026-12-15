use std::path::{Path as FsPath, PathBuf};

use axum::{
    body::Body,
    extract::{Path, Query, Request, State as AxumState},
    http::{header, HeaderValue},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use rusqlite::{named_params, OptionalExtension, Row};
use serde::Deserialize;
use serde_json::{json, Value};
use tower::ServiceExt;
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use crate::{
    error::{ApiResult, AppError},
    library, media, subtitles, State,
};

pub fn router(state: State) -> Router {
    let index = state.cfg.web_dist.join("index.html");
    let web = ServeDir::new(&state.cfg.web_dist).fallback(ServeFile::new(index));
    let api = Router::new()
        .route("/home", get(home))
        .route("/movies", get(movies))
        .route("/movies/{id}", get(movie))
        .route("/movies/{id}/image/{kind}", get(image))
        .route("/movies/{id}/stream", get(stream))
        .route("/movies/{id}/remux", get(remux))
        .route("/movies/{id}/subtitles/{track}", get(subtitle_cues))
        .route("/movies/{id}/progress", put(save_progress))
        .route("/arriving", get(arriving))
        .route("/sync", post(sync));
    Router::new()
        .nest("/api", api)
        .fallback_service(web)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

const CARD: &str =
    "SELECT m.id, m.title, m.year, m.runtime_min, m.genres, m.resolution, m.audio_codec, m.audio_channels,
                           p.position_s, p.duration_s
                    FROM movies m LEFT JOIN progress p ON p.movie_id = m.id";

fn card(row: &Row) -> rusqlite::Result<Value> {
    let genres: String = row.get("genres")?;
    let position: Option<f64> = row.get("position_s")?;
    Ok(json!({
        "id": row.get::<_, i64>("id")?,
        "title": row.get::<_, String>("title")?,
        "year": row.get::<_, Option<i64>>("year")?,
        "runtime": row.get::<_, Option<i64>>("runtime_min")?,
        "genres": serde_json::from_str::<Value>(&genres).unwrap_or_default(),
        "resolution": row.get::<_, Option<String>>("resolution")?,
        "audioCodec": row.get::<_, Option<String>>("audio_codec")?,
        "audioChannels": row.get::<_, Option<f64>>("audio_channels")?,
        "progress": position.map(|p| json!({ "position": p, "duration": row.get::<_, f64>("duration_s").unwrap_or(0.0) })),
    }))
}

async fn cards(state: &State, sql: String, query: Option<String>) -> anyhow::Result<Vec<Value>> {
    state
        .db
        .call(move |conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = match &query {
                Some(q) => stmt.query_map(named_params! { ":q": q }, card)?.collect(),
                None => stmt.query_map([], card)?.collect(),
            };
            rows
        })
        .await
}

async fn home(AxumState(state): AxumState<State>) -> ApiResult<Json<Value>> {
    let resume = format!(
        "{CARD} WHERE p.position_s > 30 AND p.position_s < p.duration_s * 0.95 ORDER BY p.updated_at DESC LIMIT 12"
    );
    let recent = format!("{CARD} ORDER BY m.added_at DESC LIMIT 18");
    Ok(Json(json!({
        "continue": cards(&state, resume, None).await?,
        "recent": cards(&state, recent, None).await?,
    })))
}

#[derive(Deserialize)]
struct Search {
    q: Option<String>,
}

async fn movies(AxumState(state): AxumState<State>, Query(search): Query<Search>) -> ApiResult<Json<Vec<Value>>> {
    let q = search.q.map(|q| q.trim().to_owned()).filter(|q| !q.is_empty());
    let filter = if q.is_some() {
        "WHERE m.title LIKE '%' || :q || '%'"
    } else {
        ""
    };
    Ok(Json(
        cards(&state, format!("{CARD} {filter} ORDER BY m.sort_title"), q).await?,
    ))
}

/// Where a film's file is, plus its cached ffprobe output (probed on first use).
async fn located(state: &State, id: i64) -> ApiResult<(PathBuf, Value)> {
    let found = state
        .db
        .call(move |conn| {
            conn.query_row("SELECT path, probe FROM movies WHERE id = ?1", [id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
            })
            .optional()
        })
        .await?;
    let (path, cached) = found.ok_or(AppError::NotFound)?;
    let path = PathBuf::from(path);
    if let Some(probe) = cached.and_then(|p| serde_json::from_str(&p).ok()) {
        return Ok((path, probe));
    }
    let probe = media::probe(&path).await?;
    let stored = probe.to_string();
    state
        .db
        .call(move |conn| conn.execute("UPDATE movies SET probe = ?1 WHERE id = ?2", (stored, id)))
        .await?;
    Ok((path, probe))
}

async fn movie(AxumState(state): AxumState<State>, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let (path, probe) = located(&state, id).await?;
    let (mut card, overview) = state
        .db
        .call(move |conn| {
            conn.query_row(
                &format!("SELECT m.overview AS overview, c.* FROM ({CARD}) c JOIN movies m USING (id) WHERE c.id = ?1"),
                [id],
                |r| Ok((card(r)?, r.get::<_, Option<String>>("overview")?)),
            )
        })
        .await?;
    let subtitle_path = path.clone();
    let subtitles = tokio::task::spawn_blocking({
        let probe = probe.clone();
        move || subtitles::tracks(&subtitle_path, &probe)
    })
    .await?;
    card["overview"] = json!(overview);
    card["playback"] = json!(media::playback(&path, &probe));
    card["audio"] = json!(media::audio_tracks(&probe));
    card["subtitles"] = json!(subtitles);
    Ok(Json(card))
}

/// Serves a file with Range support and a chosen cache policy.
async fn serve_file(path: &FsPath, req: Request, cache: &'static str) -> ApiResult<Response> {
    let mut res = ServeFile::new(path).oneshot(req).await?.map(Body::new);
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    Ok(res)
}

async fn stream(AxumState(state): AxumState<State>, Path(id): Path<i64>, req: Request) -> ApiResult<Response> {
    let (path, _) = located(&state, id).await?;
    serve_file(&path, req, "private, max-age=0").await
}

#[derive(Deserialize)]
struct RemuxParams {
    #[serde(default)]
    t: f64,
    #[serde(default)]
    a: usize,
}

async fn remux(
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

async fn image(
    AxumState(state): AxumState<State>,
    Path((id, kind)): Path<(i64, String)>,
    req: Request,
) -> ApiResult<Response> {
    let (column, size) = match kind.as_str() {
        "poster" => ("poster_url", "w500"),
        "backdrop" => ("backdrop_url", "w1280"),
        _ => return Err(AppError::BadRequest("kind must be poster or backdrop")),
    };
    let cached = state.cfg.data.join("img").join(format!("{id}-{kind}.jpg"));
    if !cached.exists() {
        let url = state
            .db
            .call(move |conn| {
                conn.query_row(&format!("SELECT {column} FROM movies WHERE id = ?1"), [id], |r| {
                    r.get::<_, Option<String>>(0)
                })
                .optional()
            })
            .await?
            .flatten()
            .ok_or(AppError::NotFound)?;
        // Radarr stores the full-size address; ask TMDB for a size a screen needs.
        let bytes = state
            .http
            .get(url.replace("/original/", &format!("/{size}/")))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let partial = cached.with_extension("part");
        tokio::fs::write(&partial, &bytes).await?;
        tokio::fs::rename(&partial, &cached).await?;
    }
    serve_file(&cached, req, "private, max-age=604800").await
}

async fn subtitle_cues(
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
struct Progress {
    position: f64,
    duration: f64,
}

async fn save_progress(
    AxumState(state): AxumState<State>,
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
                "INSERT INTO progress (movie_id, position_s, duration_s) VALUES (?1, ?2, ?3)
                 ON CONFLICT(movie_id) DO UPDATE SET position_s = ?2, duration_s = ?3, updated_at = datetime('now')",
                (id, p.position, p.duration),
            )
        })
        .await?;
    Ok(())
}

/// What Radarr is downloading right now.
async fn arriving(AxumState(state): AxumState<State>) -> ApiResult<Json<Vec<Value>>> {
    let queue: Value = library::radarr_get(&state, "queue?pageSize=50&includeMovie=true")
        .await?
        .json()
        .await?;
    let items = queue["records"].as_array().into_iter().flatten().map(|r| {
        let (size, left) = (r["size"].as_f64().unwrap_or(0.0), r["sizeleft"].as_f64().unwrap_or(0.0));
        json!({
            "id": r["id"],
            "title": r["movie"]["title"].as_str().or(r["title"].as_str()),
            "percent": if size > 0.0 { ((size - left) / size * 100.0).round() } else { 0.0 },
            "timeleft": r["timeleft"],
            "status": r["status"],
        })
    });
    Ok(Json(items.collect()))
}

async fn sync(AxumState(state): AxumState<State>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "movies": library::sync_movies(&state).await? })))
}
