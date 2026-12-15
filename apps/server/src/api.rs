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
        .route("/people/{id}/image", get(person_image))
        .route("/arriving", get(arriving))
        .route("/sync", post(sync));
    Router::new()
        .nest("/api", api)
        .fallback_service(web)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

const CARD: &str =
    "SELECT m.id, m.title, m.year, m.runtime_min, m.genres, m.resolution, m.audio_codec, m.audio_channels, m.ratings, m.logo_url IS NOT NULL AS has_logo,
                           p.position_s, p.duration_s
                    FROM movies m LEFT JOIN progress p ON p.movie_id = m.id";

/// A column that holds JSON.
fn parsed(row: &Row, column: &str) -> rusqlite::Result<Value> {
    Ok(serde_json::from_str(&row.get::<_, String>(column)?).unwrap_or_default())
}

fn card(row: &Row) -> rusqlite::Result<Value> {
    let position: Option<f64> = row.get("position_s")?;
    Ok(json!({
        "id": row.get::<_, i64>("id")?,
        "title": row.get::<_, String>("title")?,
        "year": row.get::<_, Option<i64>>("year")?,
        "runtime": row.get::<_, Option<i64>>("runtime_min")?,
        "genres": parsed(row, "genres")?,
        "resolution": row.get::<_, Option<String>>("resolution")?,
        "audioCodec": row.get::<_, Option<String>>("audio_codec")?,
        "audioChannels": row.get::<_, Option<f64>>("audio_channels")?,
        "ratings": parsed(row, "ratings")?,
        "hasLogo": row.get::<_, bool>("has_logo")?,
        "progress": position.map(|p| json!({ "position": p, "duration": row.get::<_, f64>("duration_s").unwrap_or(0.0) })),
    }))
}

async fn cards(state: &State, sql: String, query: Option<String>) -> anyhow::Result<Vec<Value>> {
    state
        .db
        .call(move |conn| {
            let mut stmt = conn.prepare(&sql)?;
            let rows = match &query {
                Some(q) => stmt
                    .query_map(named_params! { ":p": format!("%{q}%") }, card)?
                    .collect(),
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
    // One box searches titles, people, genres, keywords, collections and studios.
    let filter = if q.is_some() {
        "WHERE m.title LIKE :p OR m.original_title LIKE :p OR m.collection LIKE :p OR m.studio LIKE :p
            OR m.genres LIKE :p OR m.keywords LIKE :p
            OR EXISTS (SELECT 1 FROM credits c WHERE c.movie_id = m.id AND c.name LIKE :p)"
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
    let mut card = state
        .db
        .call(move |conn| {
            let text = |r: &Row, column: &str| r.get::<_, Option<String>>(column);
            let mut card = conn.query_row(
                &format!("SELECT m.*, c.position_s, c.duration_s, c.has_logo FROM ({CARD}) c JOIN movies m USING (id) WHERE c.id = ?1"),
                [id],
                |r| {
                    let mut card = card(r)?;
                    card["overview"] = json!(text(r, "overview")?);
                    card["originalTitle"] = json!(text(r, "original_title")?);
                    card["originalLanguage"] = json!(text(r, "original_language")?);
                    card["certification"] = json!(text(r, "certification")?);
                    card["studio"] = json!(text(r, "studio")?);
                    card["collection"] = json!(text(r, "collection")?);
                    card["released"] = json!(text(r, "released")?);
                    card["trailer"] = json!(text(r, "trailer")?);
                    card["imdbId"] = json!(text(r, "imdb_id")?);
                    card["tmdbId"] = json!(r.get::<_, Option<i64>>("tmdb_id")?);
                    card["keywords"] = parsed(r, "keywords")?;
                    Ok(card)
                },
            )?;
            let people = conn
                .prepare("SELECT kind, person_id, name, role, image_url IS NOT NULL FROM credits WHERE movie_id = ?1 ORDER BY ord")?
                .query_map([id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        json!({ "id": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?,
                                "role": r.get::<_, Option<String>>(3)?, "hasImage": r.get::<_, bool>(4)? }),
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let of = |kind: &str| people.iter().filter(|(k, _)| k == kind).map(|(_, p)| p.clone()).collect::<Vec<_>>();
            card["cast"] = json!(of("cast"));
            card["crew"] = json!(of("crew"));
            Ok(card)
        })
        .await?;
    let subtitle_path = path.clone();
    let subtitles = tokio::task::spawn_blocking({
        let probe = probe.clone();
        move || subtitles::tracks(&subtitle_path, &probe)
    })
    .await?;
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

/// Serves an image from the local cache, fetching it from TMDB the first time.
/// Radarr stores the full-size address; `size` asks TMDB for what a screen needs.
async fn cached_image(
    state: &State,
    name: String,
    size: &str,
    url: Option<String>,
    req: Request,
) -> ApiResult<Response> {
    let cached = state.cfg.data.join("img").join(name);
    if !cached.exists() {
        let url = url
            .ok_or(AppError::NotFound)?
            .replace("/original/", &format!("/{size}/"));
        let bytes = state.http.get(url).send().await?.error_for_status()?.bytes().await?;
        let partial = cached.with_extension("part");
        tokio::fs::write(&partial, &bytes).await?;
        tokio::fs::rename(&partial, &cached).await?;
    }
    serve_file(&cached, req, "private, max-age=604800").await
}

async fn image_url(state: &State, sql: &'static str, id: i64) -> anyhow::Result<Option<String>> {
    let found = state
        .db
        .call(move |conn| conn.query_row(sql, [id], |r| r.get::<_, Option<String>>(0)).optional())
        .await?;
    Ok(found.flatten())
}

async fn image(
    AxumState(state): AxumState<State>,
    Path((id, kind)): Path<(i64, String)>,
    req: Request,
) -> ApiResult<Response> {
    let (sql, size) = match kind.as_str() {
        "poster" => ("SELECT poster_url FROM movies WHERE id = ?1", "w500"),
        "backdrop" => ("SELECT backdrop_url FROM movies WHERE id = ?1", "w1280"),
        "logo" => ("SELECT logo_url FROM movies WHERE id = ?1", "w500"),
        _ => return Err(AppError::BadRequest("kind must be poster, backdrop or logo")),
    };
    let url = image_url(&state, sql, id).await?;
    cached_image(&state, format!("{id}-{kind}.jpg"), size, url, req).await
}

async fn person_image(AxumState(state): AxumState<State>, Path(id): Path<i64>, req: Request) -> ApiResult<Response> {
    let sql = "SELECT image_url FROM credits WHERE person_id = ?1 AND image_url IS NOT NULL LIMIT 1";
    let url = image_url(&state, sql, id).await?;
    cached_image(&state, format!("person-{id}.jpg"), "w185", url, req).await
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
