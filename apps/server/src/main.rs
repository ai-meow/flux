mod admin;
mod api;
mod auth;
mod config;
mod connect;
mod cuts;
mod db;
mod error;
mod hls;
mod home;
mod lang;
mod library;
mod marks;
mod media;
mod movies;
mod playback;
mod radarr;
mod settings;
mod shows;
mod sonarr;
mod subtitles;

use std::{
    sync::{Arc, RwLock},
    time::Duration,
};

use config::Config;
use db::Db;
use settings::Settings;
use tokio::sync::Notify;

pub struct AppState {
    pub cfg: Config,
    pub db: Db,
    pub http: reqwest::Client,
    pub throttle: auth::Throttle,
    pub devices: connect::Devices,
    /// Wakes the library sync before its next scheduled run.
    pub sync_now: Notify,
    /// Stills are cut one at a time: the server is a small machine.
    pub stills: tokio::sync::Semaphore,
    pub hls: hls::Hls,
    settings: RwLock<Settings>,
}

impl AppState {
    pub fn settings(&self) -> Settings {
        self.settings.read().expect("settings lock poisoned").clone()
    }

    pub fn set_settings(&self, settings: Settings) {
        *self.settings.write().expect("settings lock poisoned") = settings;
    }
}

pub type State = Arc<AppState>;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt::init();

    let cfg = Config::from_env();
    std::fs::create_dir_all(cfg.data.join("img"))?;
    std::fs::create_dir_all(cfg.data.join("subs"))?;
    std::fs::create_dir_all(cfg.data.join("stills"))?;
    let db_path = cfg.data.join("flux.sqlite");
    let db = Db::open(&db_path)?;
    private(&cfg.data, 0o700)?;
    private(&db_path, 0o600)?;

    let settings = db.call(|conn| Settings::load(conn)).await?;
    let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).build()?;
    let port = cfg.port;
    let state: State = Arc::new(AppState {
        cfg,
        db,
        http,
        throttle: auth::Throttle::default(),
        devices: connect::Devices::default(),
        sync_now: Notify::new(),
        stills: tokio::sync::Semaphore::new(1),
        hls: hls::Hls::new(),
        settings: RwLock::new(settings),
    });

    tokio::spawn(sync_loop(state.clone()));

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    tracing::info!("flux listening on http://0.0.0.0:{port}");
    // No draining: a video stream would hold the server open, and SQLite is safe to stop at any time.
    tokio::select! {
        served = axum::serve(listener, api::router(state)) => served?,
        () = stop_signal() => tracing::info!("stopping"),
    }
    Ok(())
}

/// Resolves on Ctrl-C or on `docker stop`. As the first process of a container,
/// the server would otherwise ignore the request and be killed ten seconds later.
async fn stop_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut terminate = signal(SignalKind::terminate()).expect("the terminate signal can be listened to");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}

/// The data folder holds password hashes and API keys: only this user may read it.
fn private(path: &std::path::Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

/// Keeps the library in step with Radarr: every 15 minutes, or when asked.
async fn sync_loop(state: State) {
    loop {
        match library::sync(&state).await {
            Ok(report) => tracing::info!("library synced: {report}"),
            Err(e) => tracing::warn!("library sync failed: {e:#}"),
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(15 * 60)) => {}
            () = state.sync_now.notified() => {}
        }
    }
}
