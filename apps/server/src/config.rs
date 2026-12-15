use std::{env, path::PathBuf};

/// What the process needs to start. Everything else is a setting an admin edits in the app.
pub struct Config {
    pub data: PathBuf,
    pub port: u16,
    pub web_dist: PathBuf,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            data: env::var("FLUX_DATA").unwrap_or_else(|_| "./data".into()).into(),
            port: env::var("FLUX_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4680),
            web_dist: env::var("FLUX_WEB_DIST")
                .unwrap_or_else(|_| "./apps/web/dist".into())
                .into(),
        }
    }
}
