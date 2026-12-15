mod api;
mod config;
mod db;
mod error;
mod library;
mod media;
mod subtitles;

use std::{sync::Arc, time::Duration};

use config::Config;
use db::Db;

pub struct AppState {
    pub cfg: Config,
    pub db: Db,
    pub http: reqwest::Client,
}

pub type State = Arc<AppState>;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt::init();

    let cfg = Config::from_env()?;
    std::fs::create_dir_all(cfg.data.join("img"))?;
    std::fs::create_dir_all(cfg.data.join("subs"))?;
    let db = Db::open(&cfg.data.join("flux.sqlite"))?;
    let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build()?;
    let port = cfg.port;
    let state: State = Arc::new(AppState { cfg, db, http });

    tokio::spawn(sync_loop(state.clone()));

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!("flux listening on http://0.0.0.0:{port}");
    axum::serve(listener, api::router(state)).await?;
    Ok(())
}

/// Keeps the library in step with Radarr.
async fn sync_loop(state: State) {
    loop {
        match library::sync_movies(&state).await {
            Ok(n) => tracing::info!("library synced: {n} movies"),
            Err(e) => tracing::warn!("library sync failed: {e:#}"),
        }
        match library::sync_credits(&state).await {
            Ok(0) => {}
            Ok(n) => tracing::info!("cast and crew fetched for {n} movies"),
            Err(e) => tracing::warn!("cast and crew sync failed: {e:#}"),
        }
        match library::sync_logos(&state).await {
            Ok(0) => {}
            Ok(n) => tracing::info!("title logos found for {n} movies"),
            Err(e) => tracing::warn!("title logo sync failed: {e:#}"),
        }
        tokio::time::sleep(Duration::from_secs(15 * 60)).await;
    }
}
