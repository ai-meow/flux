//! Show pages, and which episode comes next for a user.

use axum::{
    extract::{Path, Query, State as AxumState},
    Extension, Json,
};
use rusqlite::{named_params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};

use crate::{
    api::{parsed, progress, rows, Search},
    auth::User,
    error::{ApiResult, AppError},
    State,
};

pub const EPISODE_SEEN: f64 = 0.90;

pub const CARD: &str = "SELECT s.*, s.logo_url IS NOT NULL AS has_logo,
                               (SELECT COUNT(DISTINCT season) FROM episodes e WHERE e.show_id = s.id AND season > 0) AS seasons,
                               (SELECT COUNT(*) FROM episodes e WHERE e.show_id = s.id) AS episodes,
                               (SELECT COUNT(*) FROM episodes e JOIN progress p ON p.video_id = e.video_id AND p.user_id = :user
                                 WHERE e.show_id = s.id AND p.position_s >= p.duration_s * 0.90) AS watched,
                               EXISTS (SELECT 1 FROM episodes e JOIN progress p ON p.video_id = e.video_id AND p.user_id = :user
                                        WHERE e.show_id = s.id) AS started,
                               EXISTS (SELECT 1 FROM likes l WHERE l.user_id = :user AND l.kind = 'show' AND l.item_id = s.id) AS liked
                        FROM shows s";

pub fn card(row: &Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, i64>("id")?,
        "title": row.get::<_, String>("title")?,
        "year": row.get::<_, Option<i64>>("year")?,
        "genres": parsed(row, "genres")?,
        "rating": row.get::<_, Option<f64>>("rating")?,
        "network": row.get::<_, Option<String>>("network")?,
        "ended": row.get::<_, Option<String>>("status")?.as_deref() == Some("ended"),
        "seasons": row.get::<_, i64>("seasons")?,
        "episodes": row.get::<_, i64>("episodes")?,
        "hasLogo": row.get::<_, bool>("has_logo")?,
        // Episodes this user has seen to the end, and whether any was ever played.
        "watched": row.get::<_, i64>("watched")?,
        "started": row.get::<_, bool>("started")?,
        "liked": row.get::<_, bool>("liked")?,
    }))
}

const EPISODE: &str = "SELECT e.*, p.position_s, p.duration_s, p.updated_at
                       FROM episodes e LEFT JOIN progress p ON p.video_id = e.video_id AND p.user_id = :user";

pub fn episode(row: &Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, i64>("id")?,
        "showId": row.get::<_, i64>("show_id")?,
        "videoId": row.get::<_, i64>("video_id")?,
        "season": row.get::<_, i64>("season")?,
        "number": row.get::<_, i64>("number")?,
        "title": row.get::<_, Option<String>>("title")?,
        "overview": row.get::<_, Option<String>>("overview")?,
        "airDate": row.get::<_, Option<String>>("air_date")?,
        "runtime": row.get::<_, Option<i64>>("runtime_min")?,
        "progress": progress(row)?,
    }))
}

fn finished(episode: &Value) -> bool {
    let (position, duration) = (&episode["progress"]["position"], &episode["progress"]["duration"]);
    position
        .as_f64()
        .zip(duration.as_f64())
        .is_some_and(|(p, d)| p >= d * EPISODE_SEEN)
}

type Watched = (Value, Option<String>);

/// The episode to offer next: the one in progress, else the one after the last
/// finished, else the first. With it, when the user last watched this show.
pub fn up_next(conn: &Connection, user: i64, show: i64) -> rusqlite::Result<Option<Watched>> {
    let watched = |r: &Row| Ok((episode(r)?, r.get::<_, Option<String>>("updated_at")?));
    let last: Option<Watched> = conn
        .query_row(
            &format!(
                "{EPISODE} WHERE e.show_id = :show AND p.updated_at IS NOT NULL ORDER BY p.updated_at DESC, e.season DESC, e.number DESC LIMIT 1"
            ),
            named_params! { ":user": user, ":show": show },
            watched,
        )
        .optional()?;
    // Specials (season 0) are never suggested on their own.
    let after = |season: i64, number: i64| -> rusqlite::Result<Option<Watched>> {
        conn.query_row(
            &format!(
                "{EPISODE} WHERE e.show_id = :show AND e.season > 0 AND (e.season, e.number) > (:season, :number)
                 ORDER BY e.season, e.number LIMIT 1"
            ),
            named_params! { ":user": user, ":show": show, ":season": season, ":number": number },
            watched,
        )
        .optional()
    };
    match last {
        Some((episode, at)) if !finished(&episode) => Ok(Some((episode, at))),
        Some((episode, at)) => {
            let next = after(
                episode["season"].as_i64().unwrap_or(0),
                episode["number"].as_i64().unwrap_or(0),
            )?;
            Ok(next.map(|(next, _)| (next, at)))
        }
        None => Ok(after(0, 0)?.map(|(first, _)| (first, None))),
    }
}

pub async fn list(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Query(search): Query<Search>,
) -> ApiResult<Json<Vec<Value>>> {
    let pattern = search.pattern();
    let filter = if pattern.is_some() {
        "WHERE s.title LIKE :p OR s.genres LIKE :p OR s.network LIKE :p"
    } else {
        ""
    };
    Ok(Json(
        rows(
            &state,
            Some(user.id),
            format!("{CARD} {filter} ORDER BY s.sort_title"),
            pattern,
            card,
        )
        .await?,
    ))
}

pub async fn detail(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let show = state
        .db
        .call(move |conn| {
            let found = conn.query_row(
                &format!("{CARD} WHERE s.id = :id"),
                named_params! { ":id": id, ":user": user.id },
                |r| {
                    let mut show = card(r)?;
                    show["overview"] = json!(r.get::<_, Option<String>>("overview")?);
                    show["certification"] = json!(r.get::<_, Option<String>>("certification")?);
                    show["runtime"] = json!(r.get::<_, Option<i64>>("runtime_min")?);
                    show["imdbId"] = json!(r.get::<_, Option<String>>("imdb_id")?);
                    Ok(show)
                },
            );
            let Some(mut show) = found.optional()? else {
                return Ok(None);
            };
            let episodes = conn
                .prepare(&format!(
                    "{EPISODE} WHERE e.show_id = :show ORDER BY e.season, e.number"
                ))?
                .query_map(named_params! { ":user": user.id, ":show": id }, episode)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            show["episodes"] = json!(episodes);
            show["upNext"] = json!(up_next(conn, user.id, id)?.map(|(episode, _)| episode["id"].clone()));
            Ok(Some(show))
        })
        .await?;
    show.ok_or(AppError::NotFound).map(Json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn episodes_stopped_at_credits_count_as_watched_and_advance() {
        let db = crate::db::Db::open(std::path::Path::new(":memory:")).unwrap();
        db.call(|conn| {
            conn.execute_batch(
                "INSERT INTO users (id, name, password_hash, role) VALUES (1, 'Viewer', '', 'user');
                 INSERT INTO videos (id, path) VALUES (1, '/1'), (2, '/2');
                 INSERT INTO shows (id, title, sort_title) VALUES (1, 'Show', 'show');
                 INSERT INTO episodes (id, show_id, video_id, season, number) VALUES (1,1,1,1,1), (2,1,2,1,2);
                 INSERT INTO progress (user_id, video_id, position_s, duration_s) VALUES (1,1,1349,1500);",
            )?;
            let check = |watched: i64, next: i64| -> rusqlite::Result<()> {
                let show = conn.query_row(CARD, named_params! { ":user": 1 }, card)?;
                assert_eq!(show["watched"], watched);
                assert_eq!(up_next(conn, 1, 1)?.unwrap().0["id"], next);
                Ok(())
            };
            check(0, 1)?;
            conn.execute("UPDATE progress SET position_s = 1350", [])?;
            check(1, 2)
        })
        .await
        .unwrap();
    }
}
