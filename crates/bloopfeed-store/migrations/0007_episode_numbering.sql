ALTER TABLE episodes ADD COLUMN season INTEGER;
ALTER TABLE episodes ADD COLUMN episode_number INTEGER;

-- Force one unconditional refetch so existing episodes get their season data.
UPDATE feeds SET etag = NULL, last_modified = NULL;
