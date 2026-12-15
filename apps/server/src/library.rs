//! Library sync. Radarr already knows every film, its file and its artwork,
//! so Flux reads from it instead of scanning and matching on its own.

use rusqlite::named_params;
use serde::Deserialize;
use serde_json::Value;

use crate::State;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RadarrMovie {
    id: i64,
    tmdb_id: Option<i64>,
    title: String,
    sort_title: Option<String>,
    year: Option<i64>,
    overview: Option<String>,
    runtime: Option<i64>,
    #[serde(default)]
    genres: Vec<String>,
    added: Option<String>,
    #[serde(default)]
    images: Vec<RadarrImage>,
    movie_file: Option<RadarrFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RadarrImage {
    cover_type: String,
    remote_url: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RadarrFile {
    path: String,
    size: Option<i64>,
    #[serde(default)]
    media_info: Value,
}

struct MovieRow {
    movie: RadarrMovie,
    path: String,
    size: Option<i64>,
    info: Value,
}

impl MovieRow {
    fn image(&self, kind: &str) -> Option<&str> {
        self.movie
            .images
            .iter()
            .find(|i| i.cover_type == kind)?
            .remote_url
            .as_deref()
    }

    fn info(&self, key: &str) -> Option<&str> {
        self.info.get(key)?.as_str().filter(|s| !s.is_empty())
    }
}

pub async fn radarr_get(state: &State, path: &str) -> anyhow::Result<reqwest::Response> {
    let url = format!("{}/api/v3/{path}", state.cfg.radarr_url);
    Ok(state
        .http
        .get(url)
        .header("X-Api-Key", &state.cfg.radarr_key)
        .send()
        .await?
        .error_for_status()?)
}

pub async fn sync_movies(state: &State) -> anyhow::Result<usize> {
    let movies: Vec<RadarrMovie> = radarr_get(state, "movie").await?.json().await?;
    let rows: Vec<MovieRow> = movies
        .into_iter()
        .filter_map(|mut movie| {
            let file = movie.movie_file.take()?;
            Some(MovieRow {
                path: state.cfg.local_path(&file.path),
                size: file.size,
                info: file.media_info,
                movie,
            })
        })
        .collect();
    let count = rows.len();
    // An empty answer is far more likely a Radarr hiccup than an emptied library.
    anyhow::ensure!(count > 0, "Radarr returned no films with files");

    state
        .db
        .call(move |conn| {
            let tx = conn.transaction()?;
            for row in &rows {
                let m = &row.movie;
                tx.execute(
                    "INSERT INTO movies (id, tmdb_id, title, sort_title, year, overview, runtime_min, genres, added_at,
                                         path, size, resolution, video_codec, audio_codec, audio_channels, poster_url, backdrop_url)
                     VALUES (:id, :tmdb, :title, :sort, :year, :overview, :runtime, :genres, :added,
                             :path, :size, :resolution, :vcodec, :acodec, :channels, :poster, :backdrop)
                     ON CONFLICT(id) DO UPDATE SET
                        tmdb_id=:tmdb, title=:title, sort_title=:sort, year=:year, overview=:overview,
                        runtime_min=:runtime, genres=:genres, added_at=:added,
                        probe = CASE WHEN path = :path AND size IS :size THEN probe END,
                        path=:path, size=:size, resolution=:resolution, video_codec=:vcodec, audio_codec=:acodec,
                        audio_channels=:channels, poster_url=:poster, backdrop_url=:backdrop",
                    named_params! {
                        ":id": m.id,
                        ":tmdb": m.tmdb_id,
                        ":title": m.title,
                        ":sort": m.sort_title.as_deref().unwrap_or(&m.title),
                        ":year": m.year,
                        ":overview": m.overview,
                        ":runtime": m.runtime,
                        ":genres": serde_json::to_string(&m.genres).unwrap_or_else(|_| "[]".into()),
                        ":added": m.added,
                        ":path": row.path,
                        ":size": row.size,
                        ":resolution": row.info("resolution"),
                        ":vcodec": row.info("videoCodec"),
                        ":acodec": row.info("audioCodec"),
                        ":channels": row.info.get("audioChannels").and_then(Value::as_f64),
                        ":poster": row.image("poster"),
                        ":backdrop": row.image("fanart"),
                    },
                )?;
            }
            // Films that left Radarr leave Flux too.
            let ids = rows.iter().map(|r| r.movie.id.to_string()).collect::<Vec<_>>().join(",");
            tx.execute(&format!("DELETE FROM movies WHERE id NOT IN ({ids})"), [])?;
            tx.commit()
        })
        .await?;
    Ok(count)
}
