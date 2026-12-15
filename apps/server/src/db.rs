use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use rusqlite::Connection;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS movies (
    id            INTEGER PRIMARY KEY,   -- Radarr id
    tmdb_id       INTEGER,
    title         TEXT NOT NULL,
    sort_title    TEXT NOT NULL,
    year          INTEGER,
    overview      TEXT,
    runtime_min   INTEGER,
    genres        TEXT NOT NULL DEFAULT '[]',
    added_at      TEXT,
    path          TEXT NOT NULL,
    size          INTEGER,
    resolution    TEXT,
    video_codec   TEXT,
    audio_codec   TEXT,
    audio_channels REAL,
    poster_url    TEXT,
    backdrop_url  TEXT,
    probe         TEXT                   -- ffprobe JSON, filled on first open
);
CREATE TABLE IF NOT EXISTS progress (
    movie_id    INTEGER PRIMARY KEY REFERENCES movies(id) ON DELETE CASCADE,
    position_s  REAL NOT NULL,
    duration_s  REAL NOT NULL,
    updated_at  TEXT NOT NULL DEFAULT (datetime('now'))
);
";

/// One connection behind a mutex: a single writer by construction.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self(Arc::new(Mutex::new(conn))))
    }

    pub async fn call<T, F>(&self, f: F) -> anyhow::Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> rusqlite::Result<T> + Send + 'static,
    {
        let conn = self.0.clone();
        let out = tokio::task::spawn_blocking(move || f(&mut conn.lock().expect("db mutex poisoned"))).await??;
        Ok(out)
    }
}
