//! Server-wide settings, edited by admins in the app and stored in the database.
//! Environment variables only provide the first values.

use std::{collections::HashMap, env};

use rusqlite::Connection;

#[derive(Clone, Default)]
pub struct Settings {
    pub radarr_url: String,
    pub radarr_key: String,
    pub sonarr_url: String,
    pub sonarr_key: String,
    /// Optional: adds title logos, which Radarr rarely has.
    pub tmdb_key: String,
    /// Rewrites a path as Radarr sees it (`path_from…`) into one this process can open (`path_to…`).
    pub path_from: String,
    pub path_to: String,
}

impl Settings {
    pub fn load(conn: &Connection) -> rusqlite::Result<Self> {
        let stored: HashMap<String, String> = conn
            .prepare("SELECT key, value FROM settings")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let value = |key: &str, variable: &str| {
            stored
                .get(key)
                .cloned()
                .or_else(|| env::var(variable).ok())
                .unwrap_or_default()
        };
        let (env_from, env_to) = env::var("FLUX_PATH_MAP")
            .ok()
            .and_then(|map| map.split_once('=').map(|(a, b)| (a.to_owned(), b.to_owned())))
            .unwrap_or_default();
        Ok(Self {
            radarr_url: value("radarr_url", "FLUX_RADARR_URL").trim_end_matches('/').to_owned(),
            radarr_key: value("radarr_key", "FLUX_RADARR_KEY"),
            sonarr_url: value("sonarr_url", "FLUX_SONARR_URL").trim_end_matches('/').to_owned(),
            sonarr_key: value("sonarr_key", "FLUX_SONARR_KEY"),
            tmdb_key: value("tmdb_key", "FLUX_TMDB_KEY"),
            path_from: stored.get("path_from").cloned().unwrap_or(env_from),
            path_to: stored.get("path_to").cloned().unwrap_or(env_to),
        })
    }

    pub fn save(&self, conn: &mut Connection) -> rusqlite::Result<()> {
        let tx = conn.transaction()?;
        for (key, value) in [
            ("radarr_url", &self.radarr_url),
            ("radarr_key", &self.radarr_key),
            ("sonarr_url", &self.sonarr_url),
            ("sonarr_key", &self.sonarr_key),
            ("tmdb_key", &self.tmdb_key),
            ("path_from", &self.path_from),
            ("path_to", &self.path_to),
        ] {
            tx.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
                (key, value),
            )?;
        }
        tx.commit()
    }

    pub fn local_path(&self, remote: &str) -> String {
        match remote.strip_prefix(self.path_from.as_str()) {
            Some(rest) if !self.path_from.is_empty() => format!("{}{rest}", self.path_to),
            _ => remote.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_radarr_paths_only_under_the_configured_folder() {
        let settings = Settings {
            path_from: "/media/".into(),
            path_to: "/Volumes/media/".into(),
            ..Settings::default()
        };
        assert_eq!(
            settings.local_path("/media/movies/a.mkv"),
            "/Volumes/media/movies/a.mkv"
        );
        assert_eq!(settings.local_path("/other/a.mkv"), "/other/a.mkv");
        assert_eq!(Settings::default().local_path("/media/a.mkv"), "/media/a.mkv");
    }
}
