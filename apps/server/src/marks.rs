//! What a user says about a film or a show without playing it: liked, or already seen.

use axum::{
    extract::{Path, State as AxumState},
    Extension, Json,
};
use rusqlite::{named_params, Connection};
use serde::Deserialize;

use crate::{
    auth::User,
    error::{ApiResult, AppError},
    State,
};

#[derive(Deserialize)]
pub struct Like {
    liked: bool,
}

fn like(conn: &Connection, user: i64, kind: &str, id: i64, liked: bool) -> rusqlite::Result<usize> {
    let sql = if liked {
        "INSERT OR IGNORE INTO likes (user_id, kind, item_id) VALUES (:user, :kind, :id)"
    } else {
        "DELETE FROM likes WHERE user_id = :user AND kind = :kind AND item_id = :id"
    };
    conn.execute(sql, named_params! { ":user": user, ":kind": kind, ":id": id })
}

pub async fn like_movie(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Path(id): Path<i64>,
    Json(Like { liked }): Json<Like>,
) -> ApiResult<()> {
    state
        .db
        .call(move |conn| like(conn, user.id, "movie", id, liked))
        .await?;
    Ok(())
}

pub async fn like_show(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Path(id): Path<i64>,
    Json(Like { liked }): Json<Like>,
) -> ApiResult<()> {
    state
        .db
        .call(move |conn| like(conn, user.id, "show", id, liked))
        .await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Watched {
    watched: bool,
    /// For a show: only this season. Left out, the whole show.
    season: Option<i64>,
}

/// Marks the videos `which` selects as seen to the end, or as never played.
/// `which` is a query giving video ids; it may use `:id` and `:season`.
fn mark(
    conn: &Connection,
    user: i64,
    which: &str,
    id: i64,
    season: Option<i64>,
    watched: bool,
) -> rusqlite::Result<usize> {
    // A video never played has no known length: any length will do, since seen means "at the end".
    let sql = if watched {
        format!(
            "INSERT INTO progress (user_id, video_id, position_s, duration_s)
             SELECT :user, v.id, COALESCE(p.duration_s, 1), COALESCE(p.duration_s, 1)
             FROM videos v LEFT JOIN progress p ON p.video_id = v.id AND p.user_id = :user
             WHERE v.id IN ({which})
             ON CONFLICT(user_id, video_id) DO UPDATE SET position_s = duration_s, updated_at = datetime('now')"
        )
    } else {
        format!("DELETE FROM progress WHERE user_id = :user AND video_id IN ({which})")
    };
    conn.execute(&sql, named_params! { ":user": user, ":id": id, ":season": season })
}

const ONE_VIDEO: &str = "SELECT id FROM videos WHERE id = :id AND :season IS NULL";
const EPISODES: &str = "SELECT video_id FROM episodes WHERE show_id = :id AND (:season IS NULL OR season = :season)";

pub async fn watch_video(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Path(id): Path<i64>,
    Json(Watched { watched, .. }): Json<Watched>,
) -> ApiResult<()> {
    let found = state
        .db
        .call(move |conn| mark(conn, user.id, ONE_VIDEO, id, None, watched))
        .await?;
    // Nothing to forget is fine; nothing to mark means there is no such video.
    if watched && found == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn watch_show(
    AxumState(state): AxumState<State>,
    Extension(user): Extension<User>,
    Path(id): Path<i64>,
    Json(Watched { watched, season }): Json<Watched>,
) -> ApiResult<()> {
    let found = state
        .db
        .call(move |conn| mark(conn, user.id, EPISODES, id, season, watched))
        .await?;
    if watched && found == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Db, shows};

    #[tokio::test]
    async fn a_season_marked_seen_counts_on_the_show_and_moves_what_comes_next() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        db.call(|conn| {
            conn.execute_batch(
                "INSERT INTO users (id, name, password_hash, role) VALUES (1, 'ada', 'x', 'admin');
                 INSERT INTO shows (id, title, sort_title) VALUES (5, 'Fleabag', 'fleabag');
                 INSERT INTO videos (id, path) VALUES (11, '/a'), (12, '/b'), (21, '/c');
                 INSERT INTO episodes (id, show_id, video_id, season, number) VALUES (1, 5, 11, 1, 1), (2, 5, 12, 1, 2), (3, 5, 21, 2, 1);",
            )?;
            let card = |conn: &Connection| {
                conn.query_row(&format!("{} WHERE s.id = 5", shows::CARD), named_params! { ":user": 1 }, shows::card)
            };
            assert_eq!(card(conn)?["watched"], 0);

            assert_eq!(mark(conn, 1, EPISODES, 5, Some(1), true)?, 2);
            let show = card(conn)?;
            assert_eq!((show["watched"].as_i64(), show["episodes"].as_i64()), (Some(2), Some(3)));
            assert_eq!(show["started"], true);
            let (next, _) = shows::up_next(conn, 1, 5)?.unwrap();
            assert_eq!((next["season"].as_i64(), next["number"].as_i64()), (Some(2), Some(1)));

            mark(conn, 1, EPISODES, 5, None, false)?;
            assert_eq!(card(conn)?["started"], false);

            like(conn, 1, "show", 5, true)?;
            like(conn, 1, "show", 5, true)?;
            assert_eq!(card(conn)?["liked"], true);
            like(conn, 1, "show", 5, false)?;
            assert_eq!(card(conn)?["liked"], false);
            Ok(())
        })
        .await
        .unwrap();
    }
}
