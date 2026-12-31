PRAGMA foreign_keys = ON;

CREATE TABLE feeds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    description TEXT,
    author TEXT,
    rss_url TEXT NOT NULL UNIQUE,
    image_url TEXT,
    language TEXT,
    title_exclude TEXT,
    auto_whitelist_new_episodes INTEGER,
    last_fetched_at TEXT,
    last_changed_at TEXT NOT NULL,
    etag TEXT,
    last_modified TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE episodes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid TEXT NOT NULL UNIQUE,
    feed_id INTEGER NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
    guid TEXT NOT NULL,
    download_url TEXT NOT NULL,
    title TEXT NOT NULL,
    description TEXT,
    release_date TEXT,
    duration_secs REAL,
    image_url TEXT,
    whitelisted INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'idle',
    processing_failed INTEGER NOT NULL DEFAULT 0,
    audio_path TEXT,
    processed_audio_path TEXT,
    processed_duration_secs REAL,
    transcript_json TEXT,
    ad_ranges_json TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(feed_id, guid),
    UNIQUE(feed_id, download_url)
);

CREATE TABLE jobs (
    id TEXT PRIMARY KEY,
    episode_id INTEGER NOT NULL REFERENCES episodes(id) ON DELETE CASCADE,
    status TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    max_attempts INTEGER NOT NULL DEFAULT 3,
    progress REAL NOT NULL DEFAULT 0,
    step TEXT,
    error TEXT,
    available_at TEXT NOT NULL,
    lease_until TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE UNIQUE INDEX jobs_one_active_per_episode
    ON jobs(episode_id) WHERE status IN ('queued', 'running');

CREATE INDEX jobs_claim_idx ON jobs(status, available_at, lease_until);

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    username TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE feed_tokens (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    feed_id INTEGER REFERENCES feeds(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    label TEXT,
    created_at TEXT NOT NULL,
    revoked_at TEXT,
    last_used_at TEXT
);
