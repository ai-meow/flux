//! The HTTP surface: routes, what is public, and the pieces every page shares.

use std::path::Path as FsPath;

use axum::{
    body::Body,
    extract::{Path, Query, Request, State as AxumState},
    http::{header, HeaderName, HeaderValue, StatusCode},
    middleware::{self, Next},
    response::Response,
    routing::{get, patch, post, put},
    Json, Router,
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
    admin, auth, connect,
    error::{ApiResult, AppError},
    home, marks, media, movies, playback, radarr, shows, sonarr, State,
};

pub fn router(state: State) -> Router {
    // The build leaves a .br and a .gz beside each text file, so nothing is compressed per request.
    let dist = &state.cfg.web_dist;
    let index = ServeFile::new(dist.join("index.html"))
        .precompressed_br()
        .precompressed_gzip();
    let pages = ServeDir::new(dist)
        .precompressed_br()
        .precompressed_gzip()
        .fallback(index);
    // Served apart from the pages: a missing asset is a 404, never the app's HTML under a script's name.
    let assets = ServeDir::new(dist.join("assets"))
        .precompressed_br()
        .precompressed_gzip();
    let web = Router::new()
        .nest_service("/assets", assets)
        .fallback_service(pages)
        .layer(middleware::from_fn(cache_web));

    let admin = Router::new()
        .route("/users", get(admin::users).post(admin::create_user))
        .route("/users/{id}", patch(admin::update_user).delete(admin::delete_user))
        .route("/settings", get(admin::settings).put(admin::save_settings))
        .route("/sync", post(admin::sync))
        .route_layer(middleware::from_fn(auth::require_admin));
    // Default deny: every route here needs a session.
    let private = Router::new()
        .route("/home", get(home::home))
        .route("/arriving", get(arriving))
        .route("/suggest", get(suggest))
        .route("/movies", get(movies::list))
        .route("/movies/{id}", get(movies::detail))
        .route("/shows", get(shows::list))
        .route("/shows/{id}", get(shows::detail))
        .route("/movies/{id}/like", put(marks::like_movie))
        .route("/shows/{id}/like", put(marks::like_show))
        .route("/shows/{id}/watched", put(marks::watch_show))
        .route("/videos/{id}/watched", put(marks::watch_video))
        .route("/videos/{id}/media", get(playback::media))
        .route("/videos/{id}/stream", get(playback::stream))
        .route("/videos/{id}/remux", get(playback::remux))
        .route("/videos/{id}/hls/{sound}/{file}", get(playback::hls))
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

/// Files under `/assets` carry a hash of their content in their name, so a browser may keep
/// them for good. Everything else is the app's HTML, checked on each visit so a new build shows up.
async fn cache_web(req: Request, next: Next) -> Response {
    let hashed = req.uri().path().starts_with("/assets/");
    let mut res = next.run(req).await;
    if res.status().is_success() || res.status() == StatusCode::NOT_MODIFIED {
        let policy = if hashed {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        let headers = res.headers_mut();
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(policy));
        // The same address answers with brotli, gzip or plain bytes, depending on the asker.
        headers.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    }
    res
}

/// Text is compressed; media is not, so seeking by byte range keeps working,
/// and neither are fonts, which already are.
fn compressible() -> impl Predicate {
    DefaultPredicate::new()
        .and(NotForContentType::new("font/"))
        .and(NotForContentType::new("video/"))
        .and(NotForContentType::new("audio/"))
        .and(NotForContentType::new("application/octet-stream"))
}

/// Only this origin may run scripts or load media. Inline styles stay allowed:
/// the picture-in-picture window receives the page's styles as inline sheets.
const CSP: &str =
    "default-src 'self'; img-src 'self' data:; media-src 'self' blob:; style-src 'self' 'unsafe-inline'; \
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

/// What Radarr and Sonarr are downloading right now. A source that fails is left out.
async fn arriving(AxumState(state): AxumState<State>) -> Json<Vec<Value>> {
    let (films, episodes) = tokio::join!(radarr::queue(&state), sonarr::queue(&state));
    let items = films.into_iter().chain(episodes).flatten().map(|(title, size, left)| {
        json!({ "title": title, "percent": if size > 0.0 { ((size - left) / size * 100.0).round() } else { 0.0 } })
    });
    Json(items.collect())
}

/// Names the search box can finish for the viewer: titles, people and collections
/// the library holds, where a word starts with what was typed.
async fn suggest(AxumState(state): AxumState<State>, Query(search): Query<Search>) -> ApiResult<Json<Vec<String>>> {
    let typed = search.q.unwrap_or_default();
    Ok(Json(state.db.call(move |conn| suggestions(conn, &typed)).await?))
}

fn suggestions(conn: &rusqlite::Connection, typed: &str) -> rusqlite::Result<Vec<String>> {
    // The wildcards of LIKE are not something to search for.
    let typed = typed.trim().replace(['%', '_'], "");
    if typed.chars().count() < 2 {
        return Ok(Vec::new());
    }
    // A title that starts this way first, then whoever or whatever has the most films.
    conn.prepare(
        "SELECT name FROM (
             SELECT title AS name, 0 AS kind, 1 AS films FROM movies
             UNION ALL SELECT title, 0, 1 FROM shows
             UNION ALL SELECT name, 1, COUNT(*) FROM credits GROUP BY person_id
             UNION ALL SELECT collection, 2, COUNT(*) FROM movies WHERE collection IS NOT NULL GROUP BY collection
         )
         WHERE name LIKE :start OR name LIKE :word
         GROUP BY name COLLATE NOCASE
         ORDER BY MIN(kind) = 0 AND name LIKE :start DESC, MAX(films) DESC, MIN(kind), name LIKE :start DESC, name
         LIMIT 8",
    )?
    .query_map(
        rusqlite::named_params! { ":start": format!("{typed}%"), ":word": format!("% {typed}%") },
        |row| row.get(0),
    )?
    .collect()
}

// --- Images ---------------------------------------------------------------------

const TMDB_ORIGINAL: &str = "https://image.tmdb.org/t/p/original/";

/// The address of a smaller copy of a picture, where its source has one.
/// Only TMDB serves other sizes under the same path; elsewhere the address is used as it is.
fn sized(url: String, size: &str) -> String {
    match url.strip_prefix(TMDB_ORIGINAL) {
        Some(file) => format!("https://image.tmdb.org/t/p/{size}/{file}"),
        None => url,
    }
}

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
        let url = sized(url, size);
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

#[cfg(test)]
mod tests {
    use super::{sized, suggestions};

    #[tokio::test]
    async fn suggestions_finish_a_title_or_a_name_from_any_word() {
        let db = crate::db::Db::open(std::path::Path::new(":memory:")).unwrap();
        db.call(|conn| {
            conn.execute_batch(
                "INSERT INTO videos (id, path) VALUES (1, '/1'), (2, '/2');
                 INSERT INTO movies (id, title, sort_title, video_id, added_at) VALUES
                     (1, 'Barton Fink', 'barton fink', 1, '2026-01-01'), (2, 'Inside Llewyn Davis', 'inside', 2, '2026-01-01');
                 INSERT INTO credits (movie_id, kind, ord, person_id, name) VALUES
                     (1, 'cast', 0, 7, 'John Turturro'), (2, 'cast', 0, 8, 'Finn Bartlett'), (1, 'crew', 0, 8, 'Finn Bartlett');",
            )?;
            assert_eq!(suggestions(conn, "bart")?, ["Barton Fink", "Finn Bartlett"]);
            assert_eq!(suggestions(conn, "turt")?, ["John Turturro"]);
            assert!(suggestions(conn, "b")?.is_empty());
            assert!(suggestions(conn, "art")?.is_empty());
            Ok(())
        })
        .await
        .unwrap();
    }

    #[test]
    fn only_tmdb_pictures_are_asked_in_another_size() {
        let tmdb = "https://image.tmdb.org/t/p/original/abc.jpg".to_owned();
        assert_eq!(sized(tmdb, "w500"), "https://image.tmdb.org/t/p/w500/abc.jpg");
        let tvdb = "https://artworks.thetvdb.com/banners/fanart/original/314614-4.jpg".to_owned();
        assert_eq!(sized(tvdb.clone(), "w1280"), tvdb);
    }
}
