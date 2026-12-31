CREATE TABLE podcast_cache (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    author TEXT NOT NULL,
    category TEXT,
    episode_count INTEGER,
    image_url TEXT,
    feed_url TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE VIRTUAL TABLE podcast_cache_fts USING fts5(
    id UNINDEXED,
    title,
    author,
    category,
    tokenize = 'unicode61'
);

CREATE TABLE podcast_searches (
    query TEXT PRIMARY KEY,
    fetched_at TEXT NOT NULL
);

CREATE TABLE podcast_search_items (
    query TEXT NOT NULL REFERENCES podcast_searches(query) ON DELETE CASCADE,
    podcast_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    PRIMARY KEY (query, podcast_id)
);

CREATE INDEX podcast_search_items_order ON podcast_search_items(query, position);
