//! Library sync. Radarr already knows every film, its file, its artwork and
//! its TMDB metadata, so Flux reads from it instead of scanning on its own.

use rusqlite::named_params;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::State;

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
    images: Vec<RadarrImage>,
    movie_file: Option<RadarrFile>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Titled {
    title: Option<String>,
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
    images: Vec<RadarrImage>,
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

fn non_empty(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|s| !s.is_empty())
}

pub async fn radarr_get(state: &State, path: &str) -> anyhow::Result<reqwest::Response> {
    let settings = state.settings();
    anyhow::ensure!(
        !settings.radarr_url.is_empty() && !settings.radarr_key.is_empty(),
        "Radarr is not set up yet"
    );
    let url = format!("{}/api/v3/{path}", settings.radarr_url);
    Ok(state
        .http
        .get(url)
        .header("X-Api-Key", settings.radarr_key)
        .send()
        .await?
        .error_for_status()?)
}

/// One full pass: films, then cast and crew, then title logos.
pub async fn sync(state: &State) -> anyhow::Result<String> {
    let movies = sync_movies(state).await?;
    let credits = sync_credits(state).await?;
    let logos = sync_logos(state).await?;
    Ok(format!("{movies} films, {credits} new cast lists, {logos} new logos"))
}

async fn sync_movies(state: &State) -> anyhow::Result<usize> {
    let movies: Vec<RadarrMovie> = radarr_get(state, "movie").await?.json().await?;
    let settings = state.settings();
    let rows: Vec<MovieRow> = movies
        .into_iter()
        .filter_map(|mut movie| {
            let file = movie.movie_file.take()?;
            Some(MovieRow {
                path: settings.local_path(&file.path),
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
                    "INSERT INTO movies (id, tmdb_id, imdb_id, title, sort_title, original_title, original_language, year,
                                         overview, runtime_min, certification, studio, trailer, collection, released,
                                         genres, keywords, ratings, added_at, path, size, resolution, video_codec,
                                         audio_codec, audio_channels, poster_url, backdrop_url)
                     VALUES (:id, :tmdb, :imdb, :title, :sort, :original, :language, :year,
                             :overview, :runtime, :certification, :studio, :trailer, :collection, :released,
                             :genres, :keywords, :ratings, :added, :path, :size, :resolution, :vcodec,
                             :acodec, :channels, :poster, :backdrop)
                     ON CONFLICT(id) DO UPDATE SET
                        tmdb_id=:tmdb, imdb_id=:imdb, title=:title, sort_title=:sort, original_title=:original,
                        original_language=:language, year=:year, overview=:overview, runtime_min=:runtime,
                        certification=:certification, studio=:studio, trailer=:trailer, collection=:collection,
                        released=:released, genres=:genres, keywords=:keywords, ratings=:ratings, added_at=:added,
                        probe = CASE WHEN path = :path AND size IS :size THEN probe END,
                        path=:path, size=:size, resolution=:resolution, video_codec=:vcodec, audio_codec=:acodec,
                        audio_channels=:channels, poster_url=:poster, backdrop_url=:backdrop",
                    named_params! {
                        ":id": m.id,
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
async fn sync_credits(state: &State) -> anyhow::Result<usize> {
    let pending: Vec<i64> = state
        .db
        .call(|conn| {
            conn.prepare("SELECT id FROM movies WHERE credits_synced = 0")?
                .query_map([], |r| r.get(0))?
                .collect()
        })
        .await?;
    for &movie_id in &pending {
        let credits: Vec<RadarrCredit> = radarr_get(state, &format!("credit?movieId={movie_id}"))
            .await?
            .json()
            .await?;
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

/// Looks up a title logo on TMDB for films not checked yet. Returns how many have one.
async fn sync_logos(state: &State) -> anyhow::Result<usize> {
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
