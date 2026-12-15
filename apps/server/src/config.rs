use std::{env, path::PathBuf};

use anyhow::Context;

pub struct Config {
    pub data: PathBuf,
    pub port: u16,
    pub web_dist: PathBuf,
    pub radarr_url: String,
    pub radarr_key: String,
    /// Optional: adds title logos, which Radarr rarely has.
    pub tmdb_key: Option<String>,
    /// Rewrites a path as Radarr sees it into a path this process can open.
    path_map: Option<(String, String)>,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let var = |k: &str| env::var(k).with_context(|| format!("{k} is not set"));
        let path_map = env::var("FLUX_PATH_MAP")
            .ok()
            .and_then(|v| v.split_once('=').map(|(a, b)| (a.to_owned(), b.to_owned())));
        Ok(Self {
            data: env::var("FLUX_DATA").unwrap_or_else(|_| "./data".into()).into(),
            port: env::var("FLUX_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4680),
            web_dist: env::var("FLUX_WEB_DIST")
                .unwrap_or_else(|_| "./apps/web/dist".into())
                .into(),
            radarr_url: var("FLUX_RADARR_URL")?.trim_end_matches('/').to_owned(),
            radarr_key: var("FLUX_RADARR_KEY")?,
            tmdb_key: env::var("FLUX_TMDB_KEY").ok().filter(|k| !k.is_empty()),
            path_map,
        })
    }

    pub fn local_path(&self, remote: &str) -> String {
        match &self.path_map {
            Some((from, to)) if remote.starts_with(from.as_str()) => format!("{to}{}", &remote[from.len()..]),
            _ => remote.to_owned(),
        }
    }
}
