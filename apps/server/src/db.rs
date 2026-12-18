use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use rusqlite::Connection;

/// Applied in order; `PRAGMA user_version` records how many have run.
const MIGRATIONS: [&str; 8] = [
    "CREATE TABLE IF NOT EXISTS movies (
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
    );",
    "ALTER TABLE movies ADD COLUMN original_title TEXT;
    ALTER TABLE movies ADD COLUMN original_language TEXT;
    ALTER TABLE movies ADD COLUMN imdb_id TEXT;
    ALTER TABLE movies ADD COLUMN certification TEXT;
    ALTER TABLE movies ADD COLUMN studio TEXT;
    ALTER TABLE movies ADD COLUMN trailer TEXT;            -- YouTube id
    ALTER TABLE movies ADD COLUMN collection TEXT;
    ALTER TABLE movies ADD COLUMN released TEXT;
    ALTER TABLE movies ADD COLUMN keywords TEXT NOT NULL DEFAULT '[]';
    ALTER TABLE movies ADD COLUMN ratings TEXT NOT NULL DEFAULT '{}';
    ALTER TABLE movies ADD COLUMN credits_synced INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE credits (
        movie_id    INTEGER NOT NULL REFERENCES movies(id) ON DELETE CASCADE,
        kind        TEXT NOT NULL,           -- cast | crew
        ord         INTEGER NOT NULL,
        person_id   INTEGER NOT NULL,        -- TMDB person id
        name        TEXT NOT NULL,
        role        TEXT,                    -- character, or job for crew
        image_url   TEXT,
        PRIMARY KEY (movie_id, kind, ord)
    );
    CREATE INDEX credits_person ON credits(person_id);",
    "ALTER TABLE movies ADD COLUMN logo_url TEXT;           -- the title drawn as an image
    ALTER TABLE movies ADD COLUMN logo_synced INTEGER NOT NULL DEFAULT 0;",
    "CREATE TABLE users (
        id            INTEGER PRIMARY KEY,
        name          TEXT NOT NULL UNIQUE COLLATE NOCASE,
        password_hash TEXT NOT NULL,             -- Argon2id
        role          TEXT NOT NULL CHECK (role IN ('admin', 'user')),
        prefs         TEXT NOT NULL DEFAULT '{}',
        disabled      INTEGER NOT NULL DEFAULT 0,
        created_at    TEXT NOT NULL DEFAULT (datetime('now'))
    );
    CREATE TABLE sessions (
        token_hash  TEXT PRIMARY KEY,            -- SHA-256 of the cookie, never the cookie itself
        user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        created_at  TEXT NOT NULL DEFAULT (datetime('now')),
        expires_at  TEXT NOT NULL
    );
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    -- Progress becomes per user; what was recorded before accounts existed has no owner.
    DROP TABLE progress;
    CREATE TABLE progress (
        user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        movie_id    INTEGER NOT NULL REFERENCES movies(id) ON DELETE CASCADE,
        position_s  REAL NOT NULL,
        duration_s  REAL NOT NULL,
        updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
        PRIMARY KEY (user_id, movie_id)
    );",
    // Films and episodes are both played from a row in `videos`, which owns the file and its progress.
    "CREATE TABLE videos (
        id             INTEGER PRIMARY KEY,
        path           TEXT NOT NULL UNIQUE,
        size           INTEGER,
        resolution     TEXT,
        video_codec    TEXT,
        audio_codec    TEXT,
        audio_channels REAL,
        probe          TEXT                  -- ffprobe JSON, filled on first open
    );
    INSERT INTO videos (path, size, resolution, video_codec, audio_codec, audio_channels, probe)
        SELECT path, size, resolution, video_codec, audio_codec, audio_channels, probe FROM movies;
    ALTER TABLE movies ADD COLUMN video_id INTEGER REFERENCES videos(id);
    UPDATE movies SET video_id = (SELECT id FROM videos WHERE videos.path = movies.path);
    ALTER TABLE movies DROP COLUMN path;
    ALTER TABLE movies DROP COLUMN size;
    ALTER TABLE movies DROP COLUMN resolution;
    ALTER TABLE movies DROP COLUMN video_codec;
    ALTER TABLE movies DROP COLUMN audio_codec;
    ALTER TABLE movies DROP COLUMN audio_channels;
    ALTER TABLE movies DROP COLUMN probe;
    CREATE TABLE progress_by_video (
        user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        video_id    INTEGER NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
        position_s  REAL NOT NULL,
        duration_s  REAL NOT NULL,
        updated_at  TEXT NOT NULL DEFAULT (datetime('now')),
        PRIMARY KEY (user_id, video_id)
    );
    INSERT INTO progress_by_video
        SELECT p.user_id, m.video_id, p.position_s, p.duration_s, p.updated_at
        FROM progress p JOIN movies m ON m.id = p.movie_id;
    DROP TABLE progress;
    ALTER TABLE progress_by_video RENAME TO progress;
    CREATE TABLE shows (
        id            INTEGER PRIMARY KEY,   -- Sonarr id
        tvdb_id       INTEGER,
        imdb_id       TEXT,
        title         TEXT NOT NULL,
        sort_title    TEXT NOT NULL,
        year          INTEGER,
        overview      TEXT,
        runtime_min   INTEGER,
        certification TEXT,
        network       TEXT,
        status        TEXT,
        genres        TEXT NOT NULL DEFAULT '[]',
        rating        REAL,
        added_at      TEXT,
        poster_url    TEXT,
        backdrop_url  TEXT,
        logo_url      TEXT
    );
    CREATE TABLE episodes (
        id           INTEGER PRIMARY KEY,    -- Sonarr id
        show_id      INTEGER NOT NULL REFERENCES shows(id) ON DELETE CASCADE,
        video_id     INTEGER NOT NULL REFERENCES videos(id),
        season       INTEGER NOT NULL,
        number       INTEGER NOT NULL,
        title        TEXT,
        overview     TEXT,
        air_date     TEXT,
        runtime_min  INTEGER,
        still_url    TEXT
    );
    CREATE INDEX episodes_show ON episodes(show_id, season, number);
    CREATE INDEX episodes_video ON episodes(video_id);
    CREATE INDEX movies_video ON movies(video_id);",
    "CREATE TABLE likes (
        user_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        kind     TEXT NOT NULL CHECK (kind IN ('movie', 'show')),
        item_id  INTEGER NOT NULL,
        PRIMARY KEY (user_id, kind, item_id)
    );",
    // What TMDB recommends after a film, whether the library holds it or not.
    "CREATE TABLE similar (
        movie_id    INTEGER NOT NULL REFERENCES movies(id) ON DELETE CASCADE,
        ord         INTEGER NOT NULL,
        tmdb_id     INTEGER NOT NULL,
        title       TEXT NOT NULL,
        year        INTEGER,
        poster_url  TEXT,
        PRIMARY KEY (movie_id, ord)
    );
    ALTER TABLE movies ADD COLUMN similar_synced INTEGER NOT NULL DEFAULT 0;",
    // `cuts`: where the file can be cut into segments, as JSON.
    "ALTER TABLE shows ADD COLUMN original_language TEXT;
    ALTER TABLE videos ADD COLUMN cuts TEXT;",
];

/// One connection behind a mutex: a single writer by construction.
#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let done: usize = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (n, sql) in MIGRATIONS.iter().enumerate().skip(done) {
            conn.execute_batch(&format!("BEGIN; {sql} PRAGMA user_version = {}; COMMIT;", n + 1))?;
        }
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
