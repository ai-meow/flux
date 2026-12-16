//! The HTTP surface: routes, what is public, and the pieces every page shares.

use std::path::Path as FsPath;

use axum::{
    body::Body,
    extract::{Path, Request, State as AxumState},
    http::{header, HeaderName, HeaderValue},
    middleware,
    response::Response,
    routing::{get, patch, post, put},
    Extension, Json, Router,
};
use rusqlite::{OptionalExtension, Row, ToSql};
use serde::Deserialize;
use serde_json::{json, Value};
use tower::ServiceExt;
use tower_http::{
    compression::{
        predicate::{NotForContentType, Predicate},
        CompressionLayer, DefaultPredicate,
    },
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeaderLayer,
    trace::TraceLayer,
};

use crate::{
    admin,
    auth::{self, User},
    connect,
    error::{ApiResult, AppError},
    media, movies, playback, radarr, shows, sonarr, State,
};

pub fn router(state: State) -> Router {
    let index = state.cfg.web_dist.join("index.html");
    let web = ServeDir::new(&state.cfg.web_dist).fallback(ServeFile::new(index));

    let admin = Router::new()
        .route("/users", get(admin::users).post(admin::create_user))
        .route("/users/{id}", patch(admin::update_user).delete(admin::delete_user))
        .route("/settings", get(admin::settings).put(admin::save_settings))
        .route("/sync", post(admin::sync))
        .route_layer(middleware::from_fn(auth::require_admin));
    // Default deny: every route here needs a session.
    let private = Router::new()
        .route("/home", get(home))
        .route("/arriving", get(arriving))
        .route("/movies", get(movies::list))
        .route("/movies/{id}", get(movies::detail))
        .route("/shows", get(shows::list))
        .route("/shows/{id}", get(shows::detail))
        .route("/videos/{id}/media", get(playback::media))
        .route("/videos/{id}/stream", get(playback::stream))
        .route("/videos/{id}/remux", get(playback::remux))
        .route("/videos/{id}/still", get(playback::still))
        .route("/videos/{id}/subtitles/{track}", get(playback::subtitle_cues))
        .route("/videos/{id}/progress", put(playback::save_progress))
        .route("/images/{owner}/{id}/{kind}", get(image))
        .route("/auth/logout", post(auth::logout))
        .route("/me/prefs", put(auth::save_prefs))
        .route("/me/password", put(auth::change_password))
        .route("/me/devices", post(connect::approve))
        .nest("/admin", admin)
        .route_layer(middleware::from_fn_with_state(state.clone(), auth::require_user));
    let public = Router::new()
        .route("/auth/state", get(auth::state))
        .route("/auth/login", post(auth::login))
        .route("/auth/setup", post(auth::setup))
        .route("/auth/connect", post(connect::open))
        .route("/auth/connect/claim", post(connect::claim));
    let api = public
        .merge(private)
        .fallback(|| async { AppError::NotFound })
        .layer(middleware::from_fn(auth::same_origin));

    let header = |name: &'static str, value: &'static str| {
        SetResponseHeaderLayer::if_not_present(HeaderName::from_static(name), HeaderValue::from_static(value))
    };
    Router::new()
        .nest("/api", api)
        .fallback_service(web)
        .layer(header("x-content-type-options", "nosniff"))
        .layer(header("x-frame-options", "DENY"))
        .layer(header("referrer-policy", "same-origin"))
        .layer(header("content-security-policy", CSP))
        .layer(CompressionLayer::new().compress_when(compressible()))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Text is compressed; media is not, so seeking by byte range keeps working.
fn compressible() -> impl Predicate {
    DefaultPredicate::new()
        .and(NotForContentType::new("video/"))
        .and(NotForContentType::new("audio/"))
        .and(NotForContentType::new("application/octet-stream"))
}

/// Only this origin may run scripts or load media. Inline styles stay allowed:
/// the picture-in-picture window receives the page's styles as inline sheets.
const CSP: &str = "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; \
                   frame-ancestors 'none'; base-uri 'self'; form-action 'self'";

// --- Shared by the page modules -------------------------------------------------

#[derive(Deserialize)]
pub struct Search {
    q: Option<String>,
}

impl Search {
    /// The `LIKE` pattern for the search box, if anything was typed.
    pub fn pattern(&self) -> Option<String> {
        let q = self.q.as_deref()?.trim();
        (!q.is_empty()).then(|| format!("%{q}%"))
    }
}

/// A column that holds JSON.
pub fn parsed(row: &Row, column: &str) -> rusqlite::Result<Value> {
    Ok(serde_json::from_str(&row.get::<_, String>(column)?).unwrap_or_default())
}

/// A user's progress on the row's video, from the `position_s` and `duration_s` columns.
pub fn progress(row: &Row) -> rusqlite::Result<Value> {
    let position: Option<f64> = row.get("position_s")?;
    Ok(match position {
        Some(position) => json!({ "position": position, "duration": row.get::<_, f64>("duration_s")? }),
        None => Value::Null,
    })
}

/// Runs a list query, binding `:user` and the `:p` search pattern when the query uses them.
pub async fn rows(
    state: &State,
    user: Option<i64>,
    sql: String,
    pattern: Option<String>,
    map: fn(&Row) -> rusqlite::Result<Value>,
) -> anyhow::Result<Vec<Value>> {
    state
        .db
        .call(move |conn| {
            let mut params: Vec<(&str, &dyn ToSql)> = Vec::new();
            if let Some(user) = &user {
                params.push((":user", user));
            }
            if let Some(pattern) = &pattern {
                params.push((":p", pattern));
            }
            let rows = conn.prepare(&sql)?.query_map(params.as_slice(), map)?.collect();
            rows
        })
        .await
}

/// Serves a file with Range support and a chosen cache policy.
pub async fn serve_file(path: &FsPath, req: Request, cache: &'static str) -> ApiResult<Response> {
    let mut res = ServeFile::new(path).oneshot(req).await?.map(Body::new);
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    Ok(res)
}

// --- Home -----------------------------------------------------------------------

/// Something to resume, film or episode, in the shape the home page shows it.
/// `id` is the film's or the show's.
fn watch_item(kind: &str, id: i64, title: &Value, logo: &Value, detail: String, image: String, video: &Value) -> Value {
    json!({ "kind": kind, "id": id, "title": title, "hasLogo": logo, "detail": detail, "image": image,
            "videoId": video["videoId"], "progress": video["progress"] })
}

async fn home(AxumState(state): AxumState<State>, Extension(user): Extension<User>) -> ApiResult<Json<Value>> {
    let user = user.id;
    let resume = format!(
        "{} WHERE p.position_s > 30 AND p.position_s < p.duration_s * 0.95 ORDER BY p.updated_at DESC LIMIT 12",
        movies::CARD
    );
    let continue_watching = state
        .db
        .call(move |conn| {
            // Films in progress, and for each show being watched, its next episode.
            let mut items: Vec<(String, Value)> = conn
                .prepare(&resume)?
                .query_map(&[(":user", &user)], |r| {
                    let movie = movies::card(r)?;
                    let id = movie["id"].as_i64().unwrap_or(0);
                    let year = movie["year"].as_i64().map(|y| y.to_string()).unwrap_or_default();
                    let image = format!("/api/images/movie/{id}/backdrop");
                    let item = watch_item("movie", id, &movie["title"], &movie["hasLogo"], year, image, &movie);
                    Ok((r.get::<_, String>("updated_at")?, item))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let watched_shows: Vec<(i64, Value, Value)> = conn
                .prepare(
                    "SELECT DISTINCT s.id, s.title, s.logo_url IS NOT NULL FROM progress p
                     JOIN episodes e ON e.video_id = p.video_id JOIN shows s ON s.id = e.show_id WHERE p.user_id = ?1",
                )?
                .query_map([user], |r| {
                    Ok((r.get(0)?, json!(r.get::<_, String>(1)?), json!(r.get::<_, bool>(2)?)))
                })?
                .collect::<rusqlite::Result<_>>()?;
            for (show, title, logo) in watched_shows {
                let Some((episode, Some(watched))) = shows::up_next(conn, user, show)? else {
                    continue;
                };
                let number = format!(
                    "S{:02} E{:02}",
                    episode["season"].as_i64().unwrap_or(0),
                    episode["number"].as_i64().unwrap_or(0)
                );
                let detail = match episode["title"].as_str() {
                    Some(name) => format!("{number} · {name}"),
                    None => number,
                };
                let image = format!("/api/images/episode/{}/still", episode["id"]);
                items.push((
                    watched,
                    watch_item("episode", show, &title, &logo, detail, image, &episode),
                ));
            }
            items.sort_by(|a, b| b.0.cmp(&a.0));
            Ok(items.into_iter().take(12).map(|(_, item)| item).collect::<Vec<_>>())
        })
        .await?;
    let recent_movies = format!("{} ORDER BY m.added_at DESC LIMIT 18", movies::CARD);
    let recent_shows = format!("{} ORDER BY s.added_at DESC LIMIT 12", shows::CARD);
    Ok(Json(json!({
        "continue": continue_watching,
        "recentMovies": rows(&state, Some(user), recent_movies, None, movies::card).await?,
        "recentShows": rows(&state, None, recent_shows, None, shows::card).await?,
    })))
}

/// What Radarr and Sonarr are downloading right now. A source that fails is left out.
async fn arriving(AxumState(state): AxumState<State>) -> Json<Vec<Value>> {
    let (films, episodes) = tokio::join!(radarr::queue(&state), sonarr::queue(&state));
    let items = films.into_iter().chain(episodes).flatten().map(|(title, size, left)| {
        json!({ "title": title, "percent": if size > 0.0 { ((size - left) / size * 100.0).round() } else { 0.0 } })
    });
    Json(items.collect())
}

// --- Images ---------------------------------------------------------------------

/// Artwork, cached on disk the first time it is asked for.
async fn image(
    AxumState(state): AxumState<State>,
    Path((owner, id, kind)): Path<(String, i64, String)>,
    req: Request,
) -> ApiResult<Response> {
    // `size` is what TMDB is asked for; other sources only have one size.
    let (sql, size) = match (owner.as_str(), kind.as_str()) {
        ("movie", "poster") => ("SELECT poster_url FROM movies WHERE id = ?1", "w500"),
        ("movie", "backdrop") => ("SELECT backdrop_url FROM movies WHERE id = ?1", "w1280"),
        ("movie", "logo") => ("SELECT logo_url FROM movies WHERE id = ?1", "w500"),
        ("show", "poster") => ("SELECT poster_url FROM shows WHERE id = ?1", "w500"),
        ("show", "backdrop") => ("SELECT backdrop_url FROM shows WHERE id = ?1", "w1280"),
        ("show", "logo") => ("SELECT logo_url FROM shows WHERE id = ?1", "w500"),
        // An episode without a still borrows its show's backdrop.
        ("episode", "still") => (
            "SELECT COALESCE(e.still_url, s.backdrop_url) FROM episodes e JOIN shows s ON s.id = e.show_id WHERE e.id = ?1",
            "w500",
        ),
        ("person", "photo") => {
            ("SELECT image_url FROM credits WHERE person_id = ?1 AND image_url IS NOT NULL LIMIT 1", "w185")
        }
        _ => return Err(AppError::NotFound),
    };
    let logo = kind == "logo";
    // Logos are stored trimmed; the name keeps them apart from untrimmed ones cached by older versions.
    let name = if logo {
        format!("{owner}-{id}-logo-trimmed")
    } else {
        format!("{owner}-{id}-{kind}")
    };
    let cached = state.cfg.data.join("img").join(name);
    if !cached.exists() {
        let url = state
            .db
            .call(move |conn| conn.query_row(sql, [id], |r| r.get::<_, Option<String>>(0)).optional())
            .await?
            .flatten()
            .ok_or(AppError::NotFound)?;
        let url = url.replace("/original/", &format!("/{size}/"));
        let bytes = state.http.get(url).send().await?.error_for_status()?.bytes().await?;
        let partial = cached.with_extension("part");
        tokio::fs::write(&partial, &bytes).await?;
        if logo {
            if let Err(e) = media::trim_logo(&partial).await {
                tracing::warn!("logo left untrimmed: {e:#}");
            }
        }
        tokio::fs::rename(&partial, &cached).await?;
    }
    let mut res = serve_file(&cached, req, "private, max-age=604800").await?;
    // The cache file has no extension, so say what it is: browsers will not guess (nosniff).
    let kind = if logo { "image/png" } else { "image/jpeg" };
    res.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    Ok(res)
}
