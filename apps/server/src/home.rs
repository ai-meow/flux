//! The home page: what to resume, then rows drawn from what the library holds.
//! Both the web app and the television show these rows as they come.

use axum::{extract::State as AxumState, Extension, Json};
use rusqlite::{named_params, Connection, Row};
use serde_json::{json, Value};

use crate::{auth::User, error::ApiResult, movies, shows, State};

/// How many cards a row holds at most.
const ROW: usize = 18;

/// Something to resume, film or episode, in the shape the home page shows it.
/// `id` is the film's or the show's.
fn watch_item(kind: &str, id: i64, title: &Value, logo: &Value, detail: String, image: String, video: &Value) -> Value {
    json!({ "kind": kind, "id": id, "title": title, "hasLogo": logo, "detail": detail, "image": image,
            "videoId": video["videoId"], "progress": video["progress"] })
}

/// Films in progress, and for each show being watched, its next episode.
fn resume(conn: &Connection, user: i64) -> rusqlite::Result<Vec<Value>> {
    let films = format!(
        "{} WHERE p.position_s > 30 AND p.position_s < p.duration_s * 0.95 ORDER BY p.updated_at DESC LIMIT 12",
        movies::CARD
    );
    let mut items: Vec<(String, Value)> = conn
        .prepare(&films)?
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
    Ok(items.into_iter().take(12).map(|(_, item)| item).collect())
}

const LIKED_FILM: &str =
    "EXISTS (SELECT 1 FROM likes l WHERE l.user_id = :user AND l.kind = 'movie' AND l.item_id = m.id)";
const LIKED_SHOW: &str =
    "EXISTS (SELECT 1 FROM likes l WHERE l.user_id = :user AND l.kind = 'show' AND l.item_id = s.id)";
const DIRECTED_BY: &str =
    "EXISTS (SELECT 1 FROM credits c WHERE c.movie_id = m.id AND c.kind = 'crew' AND c.role = 'Director' AND c.name = :p)";
const IN_GENRE: &str = "EXISTS (SELECT 1 FROM json_each(m.genres) g WHERE g.value = :p)";

/// The rows under "continue watching", in the order they are shown. A row with
/// too little in it to be worth a line is left out.
fn rows(conn: &Connection, user: i64, day: i64) -> rusqlite::Result<Vec<Value>> {
    let cards = |sql: String, named: Option<&str>, card: fn(&Row) -> rusqlite::Result<Value>| {
        let mut query = conn.prepare(&sql)?;
        let found: rusqlite::Result<Vec<Value>> = match named {
            Some(name) => query
                .query_map(named_params! { ":user": user, ":p": name }, card)?
                .collect(),
            None => query.query_map(named_params! { ":user": user }, card)?.collect(),
        };
        found
    };
    // The names a row can be built around, most films first: a collection, a director, a genre.
    let names =
        |sql: &str| -> rusqlite::Result<Vec<String>> { conn.prepare(sql)?.query_map([], |r| r.get(0))?.collect() };
    let (films, series) = (movies::CARD, shows::CARD);
    let mut rows = Vec::new();
    let mut add = |id: String, title: String, kind: &str, least: usize, items: Vec<Value>| {
        if items.len() >= least {
            rows.push(json!({ "id": id, "title": title, "kind": kind, "items": items }));
        }
    };

    let new = cards(
        format!("{films} ORDER BY m.added_at DESC LIMIT {ROW}"),
        None,
        movies::card,
    )?;
    add("new-films".into(), "New films".into(), "movies", 1, new);
    let new = cards(format!("{series} ORDER BY s.added_at DESC LIMIT 12"), None, shows::card)?;
    add("new-shows".into(), "New shows".into(), "shows", 1, new);

    let liked = cards(
        format!("{films} WHERE {LIKED_FILM} ORDER BY m.sort_title"),
        None,
        movies::card,
    )?;
    add("liked-films".into(), "Films you liked".into(), "movies", 1, liked);
    let liked = cards(
        format!("{series} WHERE {LIKED_SHOW} ORDER BY s.sort_title"),
        None,
        shows::card,
    )?;
    add("liked-shows".into(), "Shows you liked".into(), "shows", 1, liked);

    let score = "json_extract(m.ratings, '$.imdb')";
    let unseen = "(p.position_s IS NULL OR p.position_s < p.duration_s * 0.95)";

    // What TMDB recommends after the last films this viewer liked or finished, kept to what the library holds.
    let sources: Vec<(i64, String, bool)> = conn
        .prepare(&format!(
            "SELECT m.id, m.title, {LIKED_FILM} AS liked FROM movies m
             LEFT JOIN progress p ON p.video_id = m.video_id AND p.user_id = :user
             WHERE similar_synced = 1 AND (liked OR p.position_s >= p.duration_s * 0.95)
             ORDER BY p.updated_at DESC NULLS LAST, m.id DESC LIMIT 3"
        ))?
        .query_map(named_params! { ":user": user }, |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (id, title, liked) in sources {
        let near = cards(
            format!(
                "{films} JOIN similar s ON s.tmdb_id = m.tmdb_id AND s.movie_id = :p WHERE {unseen} ORDER BY s.ord"
            ),
            Some(&id.to_string()),
            movies::card,
        )?;
        let title = format!("Because you {} {title}", if liked { "liked" } else { "watched" });
        add(format!("because/{id}"), title, "movies", 3, near);
    }
    let best = cards(
        format!("{films} WHERE {unseen} AND {score} >= 7.5 ORDER BY {score} DESC LIMIT {ROW}"),
        None,
        movies::card,
    )?;
    add(
        "best-unseen".into(),
        "Best rated you have not seen".into(),
        "movies",
        4,
        best,
    );

    for name in names(
        "SELECT collection FROM movies WHERE collection IS NOT NULL AND collection != ''
         GROUP BY collection HAVING COUNT(*) >= 3 ORDER BY COUNT(*) DESC, collection LIMIT 4",
    )? {
        let all = cards(
            format!("{films} WHERE m.collection = :p ORDER BY m.year"),
            Some(&name),
            movies::card,
        )?;
        let title = name.trim_end_matches(" Collection").to_string();
        add(format!("collection/{name}"), title, "movies", 3, all);
    }
    let mut directed: Vec<Value> = Vec::new();
    for name in names(
        "SELECT name FROM credits WHERE kind = 'crew' AND role = 'Director'
         GROUP BY person_id HAVING COUNT(*) >= 4 ORDER BY COUNT(*) DESC, name LIMIT 6",
    )? {
        let all = cards(
            format!("{films} WHERE {DIRECTED_BY} ORDER BY m.year"),
            Some(&name),
            movies::card,
        )?;
        // Two people who direct together would otherwise fill two rows with the same films.
        let new = all.iter().filter(|film| !directed.contains(&film["id"])).count();
        if new * 2 < all.len() {
            continue;
        }
        directed.extend(all.iter().map(|film| film["id"].clone()));
        add(
            format!("director/{name}"),
            format!("Directed by {name}"),
            "movies",
            4,
            all,
        );
    }
    for name in names(
        "SELECT g.value FROM movies m, json_each(m.genres) g
         GROUP BY g.value HAVING COUNT(*) >= 6 ORDER BY COUNT(*) DESC, g.value LIMIT 8",
    )? {
        // A different handful each day, and the same one all day so the row does not move under the viewer.
        let some = cards(
            format!("{films} WHERE {IN_GENRE} ORDER BY (m.id * {day}) % 9973 LIMIT {ROW}"),
            Some(&name),
            movies::card,
        )?;
        add(format!("genre/{name}"), name, "movies", 6, some);
    }
    Ok(rows)
}

pub async fn home(AxumState(state): AxumState<State>, Extension(user): Extension<User>) -> ApiResult<Json<Value>> {
    let home = state
        .db
        .call(move |conn| {
            let day: i64 = conn.query_row("SELECT CAST(julianday('now') AS INTEGER)", [], |r| r.get(0))?;
            Ok(json!({ "continue": resume(conn, user.id)?, "rows": rows(conn, user.id, day)? }))
        })
        .await?;
    Ok(Json(home))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[tokio::test]
    async fn a_liked_film_brings_what_goes_with_it_from_the_library() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        db.call(|conn| {
            conn.execute_batch("INSERT INTO users (id, name, password_hash, role) VALUES (1, 'ada', 'x', 'admin');")?;
            for n in 1..=5 {
                conn.execute_batch(&format!(
                    "INSERT INTO videos (id, path) VALUES ({n}, '/{n}');
                     INSERT INTO movies (id, tmdb_id, title, sort_title, genres, ratings, video_id, added_at, similar_synced)
                     VALUES ({n}, {}, 'Film {n}', 'film {n}', '[]', '{{}}', {n}, '2026-01-0{n}', {});",
                    100 + n,
                    i32::from(n == 1)
                ))?;
            }
            // Film 1 is liked; TMDB recommends films 5, 3, 2 and 4, and one the library does not hold. Film 3 is seen.
            conn.execute_batch(
                "INSERT INTO likes (user_id, kind, item_id) VALUES (1, 'movie', 1);
                 INSERT INTO similar (movie_id, ord, tmdb_id, title) VALUES
                     (1, 0, 105, 'Film 5'), (1, 1, 999, 'Elsewhere'), (1, 2, 103, 'Film 3'), (1, 3, 102, 'Film 2'), (1, 4, 104, 'Film 4');
                 INSERT INTO progress (user_id, video_id, position_s, duration_s) VALUES (1, 3, 100, 100);",
            )?;
            let rows = rows(conn, 1, 2_461_000)?;
            let row = rows.iter().find(|r| r["id"] == "because/1").expect("the row is there");
            assert_eq!(row["title"], "Because you liked Film 1");
            let ids: Vec<i64> = row["items"].as_array().unwrap().iter().filter_map(|f| f["id"].as_i64()).collect();
            assert_eq!(ids, [5, 2, 4]);
            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn rows_come_from_what_the_library_holds() {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        db.call(|conn| {
            conn.execute_batch(
                "INSERT INTO users (id, name, password_hash, role) VALUES (1, 'ada', 'x', 'admin');",
            )?;
            for n in 1..=6 {
                let collection = if n <= 3 { "'The Trilogy'" } else { "NULL" };
                conn.execute_batch(&format!(
                    "INSERT INTO videos (id, path) VALUES ({n}, '/{n}');
                     INSERT INTO movies (id, title, sort_title, year, genres, ratings, collection, video_id, added_at)
                     VALUES ({n}, 'Film {n}', 'film {n}', {}, '[\"Crime\"]', '{{\"imdb\": 8.{n}}}', {collection}, {n}, '2026-01-0{n}');",
                    1990 + n
                ))?;
            }
            conn.execute_batch(
                "INSERT INTO likes (user_id, kind, item_id) VALUES (1, 'movie', 2);
                 INSERT INTO progress (user_id, video_id, position_s, duration_s) VALUES (1, 6, 100, 100);",
            )?;
            let rows = rows(conn, 1, 2_461_000)?;
            let ids: Vec<&str> = rows.iter().filter_map(|r| r["id"].as_str()).collect();
            assert_eq!(
                ids,
                ["new-films", "liked-films", "best-unseen", "collection/The Trilogy", "genre/Crime"]
            );
            // The newest film leads, and a film already seen is not suggested again.
            assert_eq!(rows[0]["items"][0]["id"], 6);
            assert_eq!(rows[2]["items"].as_array().map(Vec::len), Some(5));
            assert_eq!(rows[2]["items"][0]["id"], 5);
            assert_eq!(rows[1]["items"][0]["liked"], true);
            Ok(())
        })
        .await
        .unwrap();
    }
}
