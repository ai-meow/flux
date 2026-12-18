//! Films come from Radarr: it already knows every film, its file, its artwork
//! and its TMDB metadata, so Flux reads from it instead of scanning on its own.

use rusqlite::named_params;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    library::{arr_get, image, non_empty, upsert_video, ArrFile, ArrImage},
    State,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RadarrMovie {
    id: i64,
    tmdb_id: Option<i64>,
    imdb_id: Option<String>,
    title: String,
    sort_title: Option<String>,
    original_title: Option<String>,
    original_language: Option<Named>,
    year: Option<i64>,
    overview: Option<String>,
    runtime: Option<i64>,
    certification: Option<String>,
    studio: Option<String>,
    you_tube_trailer_id: Option<String>,
    collection: Option<Titled>,
    in_cinemas: Option<String>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    ratings: Value,
    added: Option<String>,
    #[serde(default)]
    images: Vec<ArrImage>,
    movie_file: Option<ArrFile>,
}

#[derive(Deserialize)]
pub struct Named {
    pub name: String,
}

#[derive(Deserialize)]
struct Titled {
    title: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RadarrCredit {
    person_name: String,
    person_tmdb_id: i64,
    #[serde(rename = "type")]
    kind: String,
    character: Option<String>,
    job: Option<String>,
    #[serde(default)]
    images: Vec<ArrImage>,
}

struct MovieRow {
    movie: RadarrMovie,
    file: ArrFile,
}

impl MovieRow {
    /// `{"imdb": 8.5, "metacritic": 97}`: only the sources that have a score.
    fn ratings(&self) -> String {
        let scores: serde_json::Map<String, Value> = ["imdb", "tmdb", "metacritic", "rottenTomatoes"]
            .into_iter()
            .filter_map(|source| {
                let value = self.movie.ratings[source]["value"].as_f64().filter(|v| *v > 0.0)?;
                Some((source.to_owned(), json!(value)))
            })
            .collect();
        Value::Object(scores).to_string()
    }
}

async fn get(state: &State, path: &str) -> anyhow::Result<reqwest::Response> {
    let settings = state.settings();
    arr_get(state, &settings.radarr_url, &settings.radarr_key, path).await
}

/// What Radarr is downloading right now: `(title, size, size left)`.
pub async fn queue(state: &State) -> anyhow::Result<Vec<(String, f64, f64)>> {
    let queue: Value = get(state, "queue?pageSize=50&includeMovie=true").await?.json().await?;
    let records = queue["records"].as_array().into_iter().flatten();
    Ok(records
        .map(|r| {
            let title = r["movie"]["title"]
                .as_str()
                .or(r["title"].as_str())
                .unwrap_or("Unknown film");
            (
                title.to_owned(),
                r["size"].as_f64().unwrap_or(0.0),
                r["sizeleft"].as_f64().unwrap_or(0.0),
            )
        })
        .collect())
}

pub async fn sync_movies(state: &State) -> anyhow::Result<usize> {
    let movies: Vec<RadarrMovie> = get(state, "movie").await?.json().await?;
    let settings = state.settings();
    let rows: Vec<MovieRow> = movies
        .into_iter()
        .filter_map(|mut movie| {
            let mut file = movie.movie_file.take()?;
            file.path = settings.local_path(&file.path);
            Some(MovieRow { movie, file })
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
                let video = upsert_video(&tx, &row.file)?;
                tx.execute(
                    "INSERT INTO movies (id, video_id, tmdb_id, imdb_id, title, sort_title, original_title,
                                         original_language, year, overview, runtime_min, certification, studio, trailer,
                                         collection, released, genres, keywords, ratings, added_at, poster_url, backdrop_url)
                     VALUES (:id, :video, :tmdb, :imdb, :title, :sort, :original, :language, :year, :overview, :runtime,
                             :certification, :studio, :trailer, :collection, :released, :genres, :keywords, :ratings,
                             :added, :poster, :backdrop)
                     ON CONFLICT(id) DO UPDATE SET
                        video_id=:video, tmdb_id=:tmdb, imdb_id=:imdb, title=:title, sort_title=:sort,
                        original_title=:original, original_language=:language, year=:year, overview=:overview,
                        runtime_min=:runtime, certification=:certification, studio=:studio, trailer=:trailer,
                        collection=:collection, released=:released, genres=:genres, keywords=:keywords,
                        ratings=:ratings, added_at=:added, poster_url=:poster, backdrop_url=:backdrop",
                    named_params! {
                        ":id": m.id,
                        ":video": video,
                        ":tmdb": m.tmdb_id,
                        ":imdb": non_empty(&m.imdb_id),
                        ":title": m.title,
                        ":sort": m.sort_title.as_deref().unwrap_or(&m.title),
                        ":original": non_empty(&m.original_title).filter(|t| *t != m.title),
                        ":language": m.original_language.as_ref().map(|l| l.name.as_str()),
                        ":year": m.year,
                        ":overview": m.overview,
                        ":runtime": m.runtime,
                        ":certification": non_empty(&m.certification),
                        ":studio": non_empty(&m.studio),
                        ":trailer": non_empty(&m.you_tube_trailer_id),
                        ":collection": m.collection.as_ref().and_then(|c| non_empty(&c.title)),
                        ":released": m.in_cinemas,
                        ":genres": json!(m.genres).to_string(),
                        ":keywords": json!(m.keywords).to_string(),
                        ":ratings": row.ratings(),
                        ":added": m.added,
                        ":poster": image(&m.images, "poster"),
                        ":backdrop": image(&m.images, "fanart"),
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

/// The crew worth showing on a film page.
const CREW_JOBS: [&str; 5] = [
    "Director",
    "Screenplay",
    "Story",
    "Director of Photography",
    "Original Music Composer",
];
const CAST_SHOWN: usize = 20;

/// Fetches cast and crew for films that do not have them yet. Returns how many were filled.
pub async fn sync_credits(state: &State) -> anyhow::Result<usize> {
    let pending: Vec<i64> = state
        .db
        .call(|conn| {
            conn.prepare("SELECT id FROM movies WHERE credits_synced = 0")?
                .query_map([], |r| r.get(0))?
                .collect()
        })
        .await?;
    for &movie_id in &pending {
        let credits: Vec<RadarrCredit> = get(state, &format!("credit?movieId={movie_id}")).await?.json().await?;
        let (cast, crew): (Vec<_>, Vec<_>) = credits.into_iter().partition(|c| c.kind == "cast");
        let crew = crew
            .into_iter()
            .filter(|c| c.job.as_deref().is_some_and(|job| CREW_JOBS.contains(&job)));
        let kept: Vec<_> = cast.into_iter().take(CAST_SHOWN).chain(crew).collect();
        state
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                tx.execute("DELETE FROM credits WHERE movie_id = ?1", [movie_id])?;
                for (ord, credit) in kept.iter().enumerate() {
                    tx.execute(
                        "INSERT INTO credits (movie_id, kind, ord, person_id, name, role, image_url)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        (
                            movie_id,
                            &credit.kind,
                            ord,
                            credit.person_tmdb_id,
                            &credit.person_name,
                            credit.character.as_ref().or(credit.job.as_ref()),
                            credit.images.first().and_then(|i| i.remote_url.as_ref()),
                        ),
                    )?;
                }
                tx.execute("UPDATE movies SET credits_synced = 1 WHERE id = ?1", [movie_id])?;
                tx.commit()
            })
            .await?;
    }
    Ok(pending.len())
}

/// Asks TMDB what it recommends after the films someone liked or finished, once per film.
/// Returns how many lists were fetched.
pub async fn sync_similar(state: &State) -> anyhow::Result<usize> {
    let key = state.settings().tmdb_key;
    if key.is_empty() {
        return Ok(0);
    }
    let pending: Vec<(i64, i64)> = state
        .db
        .call(|conn| {
            conn.prepare(
                "SELECT m.id, m.tmdb_id FROM movies m
                 WHERE m.similar_synced = 0 AND m.tmdb_id IS NOT NULL
                   AND (EXISTS (SELECT 1 FROM likes l WHERE l.kind = 'movie' AND l.item_id = m.id)
                     OR EXISTS (SELECT 1 FROM progress p WHERE p.video_id = m.video_id AND p.position_s >= p.duration_s * 0.95))",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
        })
        .await?;
    for &(id, tmdb_id) in &pending {
        let found: Value = state
            .http
            .get(format!("https://api.themoviedb.org/3/movie/{tmdb_id}/recommendations"))
            .query(&[("api_key", key.as_str())])
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            // The address carries the key: keep it out of the logs.
            .map_err(reqwest::Error::without_url)?
            .json()
            .await?;
        let films: Vec<(i64, String, Option<i64>, Option<String>)> = found["results"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|film| {
                let year = film["release_date"]
                    .as_str()
                    .and_then(|date| date.get(..4)?.parse().ok());
                let poster = film["poster_path"]
                    .as_str()
                    .map(|path| format!("https://image.tmdb.org/t/p/original{path}"));
                Some((film["id"].as_i64()?, film["title"].as_str()?.to_owned(), year, poster))
            })
            .collect();
        state
            .db
            .call(move |conn| {
                let tx = conn.transaction()?;
                tx.execute("DELETE FROM similar WHERE movie_id = ?1", [id])?;
                for (ord, (tmdb_id, title, year, poster)) in films.iter().enumerate() {
                    tx.execute(
                        "INSERT INTO similar (movie_id, ord, tmdb_id, title, year, poster_url) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                        (id, ord, tmdb_id, title, year, poster),
                    )?;
                }
                tx.execute("UPDATE movies SET similar_synced = 1 WHERE id = ?1", [id])?;
                tx.commit()
            })
            .await?;
    }
    Ok(pending.len())
}

/// Looks up a title logo on TMDB for films not checked yet. Returns how many have one.
pub async fn sync_logos(state: &State) -> anyhow::Result<usize> {
    let key = state.settings().tmdb_key;
    if key.is_empty() {
        return Ok(0);
    }
    let pending: Vec<(i64, i64)> = state
        .db
        .call(|conn| {
            conn.prepare("SELECT id, tmdb_id FROM movies WHERE logo_synced = 0 AND tmdb_id IS NOT NULL")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .await?;
    let mut found = 0;
    for (id, tmdb_id) in pending {
        let images: Value = state
            .http
            .get(format!("https://api.themoviedb.org/3/movie/{tmdb_id}/images"))
            .query(&[("api_key", key.as_str()), ("include_image_language", "en,fr,null")])
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            // The address carries the key: keep it out of the logs.
            .map_err(reqwest::Error::without_url)?
            .json()
            .await?;
        // English first (it matches the titles shown), then the best rated; SVG cannot be resized by TMDB.
        let logo = images["logos"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| Some((l["file_path"].as_str().filter(|p| !p.ends_with(".svg"))?, l)))
            .max_by(|(_, a), (_, b)| {
                let rank = |l: &Value| (l["iso_639_1"] == "en", l["vote_average"].as_f64().unwrap_or(0.0));
                rank(a).partial_cmp(&rank(b)).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(path, _)| format!("https://image.tmdb.org/t/p/original{path}"));
        found += usize::from(logo.is_some());
        state
            .db
            .call(move |conn| {
                conn.execute(
                    "UPDATE movies SET logo_url = ?1, logo_synced = 1 WHERE id = ?2",
                    (logo, id),
                )
            })
            .await?;
    }
    Ok(found)
}
