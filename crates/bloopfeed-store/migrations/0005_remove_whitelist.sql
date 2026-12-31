ALTER TABLE episodes DROP COLUMN whitelisted;

ALTER TABLE feeds RENAME COLUMN auto_whitelist_new_episodes TO auto_clean_new_episodes;
