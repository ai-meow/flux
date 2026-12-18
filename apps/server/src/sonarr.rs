//! Shows come from Sonarr, the same way films come from Radarr.

use rusqlite::named_params;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    library::{arr_get, image, non_empty, upsert_video, ArrFile, ArrImage},
    radarr::Named,
    State,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Series {
    id: i64,
    tvdb_id: Option<i64>,
    imdb_id: Option<String>,
    title: String,
    sort_title: Option<String>,
    year: Option<i64>,
    overview: Option<String>,
    runtime: Option<i64>,
    certification: Option<String>,
    network: Option<String>,
    status: Option<String>,
    original_language: Option<Named>,
    #[serde(default)]
    genres: Vec<String>,
    #[serde(default)]
    ratings: Value,
    added: Option<String>,
    #[serde(default)]
    images: Vec<ArrImage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Episode {
    id: i64,
    season_number: i64,
    episode_number: i64,
    title: Option<String>,
    overview: Option<String>,
    air_date: Option<String>,
    runtime: Option<i64>,
    #[serde(default)]
    images: Vec<ArrImage>,
    episode_file: Option<ArrFile>,
}

async fn get(state: &State, path: &str) -> anyhow::Result<reqwest::Response> {
    let settings = state.settings();
    arr_get(state, &settings.sonarr_url, &settings.sonarr_key, path).await
}

/// What Sonarr is downloading right now: `(title, size, size left)`.
pub async fn queue(state: &State) -> anyhow::Result<Vec<(String, f64, f64)>> {
    let queue: Value = get(state, "queue?pageSize=50&includeSeries=true&includeEpisode=true")
        .await?
        .json()
        .await?;
    let records = queue["records"].as_array().into_iter().flatten();
    Ok(records
        .map(|r| {
            let show = r["series"]["title"].as_str().unwrap_or("Unknown show");
            let episode = match (
                r["episode"]["seasonNumber"].as_i64(),
                r["episode"]["episodeNumber"].as_i64(),
            ) {
                (Some(s), Some(e)) => format!(" · S{s:02} E{e:02}"),
                _ => String::new(),
            };
            (
                format!("{show}{episode}"),
                r["size"].as_f64().unwrap_or(0.0),
                r["sizeleft"].as_f64().unwrap_or(0.0),
            )
        })
        .collect())
}

/// Returns how many shows and episodes are in the library.
pub async fn sync_shows(state: &State) -> anyhow::Result<(usize, usize)> {
    let series: Vec<Series> = get(state, "series").await?.json().await?;
    let settings = state.settings();
    let mut shows = Vec::new();
    for show in series {
        let path = format!(
            "episode?seriesId={}&includeEpisodeFile=true&includeImages=true",
            show.id
        );
        let episodes: Vec<Episode> = get(state, &path).await?.json().await?;
        // Only what can be played: episodes without a file stay out.
        let episodes: Vec<(Episode, ArrFile)> = episodes
            .into_iter()
            .filter_map(|mut episode| {
                let mut file = episode.episode_file.take()?;
                file.path = settings.local_path(&file.path);
                Some((episode, file))
            })
            .collect();
        if !episodes.is_empty() {
            shows.push((show, episodes));
        }
    }
    let counts = (shows.len(), shows.iter().map(|(_, episodes)| episodes.len()).sum());

    state
        .db
        .call(move |conn| {
            let tx = conn.transaction()?;
            for (show, episodes) in &shows {
                tx.execute(
                    "INSERT INTO shows (id, tvdb_id, imdb_id, title, sort_title, year, overview, runtime_min, certification,
                                        network, status, genres, rating, added_at, poster_url, backdrop_url, logo_url,
                                        original_language)
                     VALUES (:id, :tvdb, :imdb, :title, :sort, :year, :overview, :runtime, :certification,
                             :network, :status, :genres, :rating, :added, :poster, :backdrop, :logo, :language)
                     ON CONFLICT(id) DO UPDATE SET
                        tvdb_id=:tvdb, imdb_id=:imdb, title=:title, sort_title=:sort, year=:year, overview=:overview,
                        runtime_min=:runtime, certification=:certification, network=:network, status=:status,
                        genres=:genres, rating=:rating, added_at=:added, poster_url=:poster, backdrop_url=:backdrop,
                        logo_url=:logo, original_language=:language",
                    named_params! {
                        ":id": show.id,
                        ":tvdb": show.tvdb_id,
                        ":imdb": non_empty(&show.imdb_id),
                        ":title": show.title,
                        ":sort": show.sort_title.as_deref().unwrap_or(&show.title),
                        ":year": show.year,
                        ":overview": show.overview,
                        ":runtime": show.runtime,
                        ":certification": non_empty(&show.certification),
                        ":network": non_empty(&show.network),
                        ":status": non_empty(&show.status),
                        ":language": show.original_language.as_ref().map(|l| l.name.as_str()),
                        ":genres": json!(show.genres).to_string(),
                        ":rating": show.ratings["value"].as_f64().filter(|v| *v > 0.0),
                        ":added": show.added,
                        ":poster": image(&show.images, "poster"),
                        ":backdrop": image(&show.images, "fanart"),
                        ":logo": image(&show.images, "clearlogo"),
                    },
                )?;
                for (episode, file) in episodes {
                    let video = upsert_video(&tx, file)?;
                    tx.execute(
                        "INSERT INTO episodes (id, show_id, video_id, season, number, title, overview, air_date,
                                               runtime_min, still_url)
                         VALUES (:id, :show, :video, :season, :number, :title, :overview, :aired, :runtime, :still)
                         ON CONFLICT(id) DO UPDATE SET
                            show_id=:show, video_id=:video, season=:season, number=:number, title=:title,
                            overview=:overview, air_date=:aired, runtime_min=:runtime, still_url=:still",
                        named_params! {
                            ":id": episode.id,
                            ":show": show.id,
                            ":video": video,
                            ":season": episode.season_number,
                            ":number": episode.episode_number,
                            ":title": non_empty(&episode.title),
                            ":overview": non_empty(&episode.overview),
                            ":aired": episode.air_date,
                            ":runtime": episode.runtime.filter(|r| *r > 0),
                            ":still": image(&episode.images, "screenshot"),
                        },
                    )?;
                }
            }
            // Whatever Sonarr no longer has leaves Flux too.
            let ids = |all: Vec<i64>| all.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
            let episode_ids = ids(shows.iter().flat_map(|(_, episodes)| episodes.iter().map(|(e, _)| e.id)).collect());
            let show_ids = ids(shows.iter().map(|(show, _)| show.id).collect());
            tx.execute(&format!("DELETE FROM episodes WHERE id NOT IN ({episode_ids})"), [])?;
            tx.execute(&format!("DELETE FROM shows WHERE id NOT IN ({show_ids})"), [])?;
            tx.commit()
        })
        .await?;
    Ok(counts)
}
