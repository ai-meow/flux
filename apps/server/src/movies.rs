//! Film pages.

use axum::{
    extract::{Path, Query, State as AxumState},
    Extension, Json,
};
use rusqlite::{named_params, OptionalExtension, Row};
use serde_json::{json, Value};

use crate::{
    api::{parsed, progress, rows, Search},
    auth::User,
    error::{ApiResult, AppError},
    State,
};

pub const CARD: &str = "SELECT m.id, m.video_id, m.title, m.year, m.runtime_min, m.genres, m.ratings, m.added_at,
                               m.logo_url IS NOT NULL AS has_logo, v.resolution, v.audio_codec, v.audio_channels,
                               p.position_s, p.duration_s, p.updated_at,
                               EXISTS (SELECT 1 FROM likes l WHERE l.user_id = :user AND l.kind = 'movie' AND l.item_id = m.id) AS liked
                        FROM movies m JOIN videos v ON v.id = m.video_id
                        LEFT JOIN progress p ON p.video_id = m.video_id AND p.user_id = :user";

pub fn card(row: &Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, i64>("id")?,
        "videoId": row.get::<_, i64>("video_id")?,
        "title": row.get::<_, String>("title")?,
        "year": row.get::<_, Option<i64>>("year")?,
        "runtime": row.get::<_, Option<i64>>("runtime_min")?,
        "genres": parsed(row, "genres")?,
        "resolution": row.get::<_, Option<String>>("resolution")?,
        "audioCodec": row.get::<_, Option<String>>("audio_codec")?,
        "audioChannels": row.get::<_, Option<f64>>("audio_channels")?,
        "ratings": parsed(row, "ratings")?,
        "hasLogo": row.get::<_, bool>("has_logo")?,
        "progress": progress(row)?,
        "liked": row.get::<_, bool>("liked")?,
    }))
}

pub async fn list(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Query(search): Query<Search>,
) -> ApiResult<Json<Vec<Value>>> {
    // One box searches titles, people, genres, keywords, collections and studios.
    let filter = "WHERE m.title LIKE :p OR m.original_title LIKE :p OR m.collection LIKE :p OR m.studio LIKE :p
                     OR m.genres LIKE :p OR m.keywords LIKE :p
                     OR EXISTS (SELECT 1 FROM credits c WHERE c.movie_id = m.id AND c.name LIKE :p)";
    let pattern = search.pattern();
    let sql = format!(
        "{CARD} {} ORDER BY m.sort_title",
        if pattern.is_some() { filter } else { "" }
    );
    Ok(Json(rows(&state, Some(user.id), sql, pattern, card).await?))
}

pub async fn detail(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let movie = state
        .db
        .call(move |conn| {
            let text = |r: &Row, column: &str| r.get::<_, Option<String>>(column);
            let found = conn.query_row(
                &format!(
                    "SELECT m.*, c.resolution, c.audio_codec, c.audio_channels, c.position_s, c.duration_s, c.has_logo, c.liked
                     FROM ({CARD}) c JOIN movies m USING (id) WHERE c.id = :id"
                ),
                named_params! { ":id": id, ":user": user.id },
                |r| {
                    let mut movie = card(r)?;
                    movie["overview"] = json!(text(r, "overview")?);
                    movie["originalTitle"] = json!(text(r, "original_title")?);
                    movie["originalLanguage"] = json!(text(r, "original_language")?);
                    movie["certification"] = json!(text(r, "certification")?);
                    movie["studio"] = json!(text(r, "studio")?);
                    movie["collection"] = json!(text(r, "collection")?);
                    movie["released"] = json!(text(r, "released")?);
                    movie["trailer"] = json!(text(r, "trailer")?);
                    movie["imdbId"] = json!(text(r, "imdb_id")?);
                    movie["tmdbId"] = json!(r.get::<_, Option<i64>>("tmdb_id")?);
                    movie["keywords"] = parsed(r, "keywords")?;
                    Ok(movie)
                },
            );
            let Some(mut movie) = found.optional()? else {
                return Ok(None);
            };
            let people = conn
                .prepare(
                    "SELECT kind, person_id, name, role, image_url IS NOT NULL FROM credits
                     WHERE movie_id = ?1 ORDER BY ord",
                )?
                .query_map([id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        json!({ "id": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?,
                                "role": r.get::<_, Option<String>>(3)?, "hasImage": r.get::<_, bool>(4)? }),
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let of = |kind: &str| {
                people
                    .iter()
                    .filter(|(k, _)| k == kind)
                    .map(|(_, p)| p.clone())
                    .collect::<Vec<_>>()
            };
            movie["cast"] = json!(of("cast"));
            movie["crew"] = json!(of("crew"));
            Ok(Some(movie))
        })
        .await?;
    movie.ok_or(AppError::NotFound).map(Json)
}
