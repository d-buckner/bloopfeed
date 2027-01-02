use chrono::{DateTime, SecondsFormat, Utc};
use bloopfeed_core::feed::{
    EpisodeInput, EpisodeStatus, ExistingEpisode, FeedMeta,
};
use bloopfeed_core::jobs::{retry_delay_secs, should_retry, JobStatus, RetryPolicy};
use bloopfeed_core::time::TimeRange;
use bloopfeed_core::transcript::Transcript;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous,
};
use sqlx::{Row, SqlitePool};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration as StdDuration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("invalid stored data: {0}")]
    Data(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewFeed {
    pub rss_url: String,
    pub title: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub image_url: Option<String>,
    pub language: Option<String>,
    pub title_exclude: Option<String>,
    pub auto_clean_new_episodes: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeedRecord {
    pub id: i64,
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub rss_url: String,
    pub image_url: Option<String>,
    pub language: Option<String>,
    pub title_exclude: Option<String>,
    pub auto_clean_new_episodes: Option<bool>,
    pub last_fetched_at: Option<DateTime<Utc>>,
    pub last_changed_at: DateTime<Utc>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl FeedRecord {
    pub fn meta(&self) -> FeedMeta {
        FeedMeta {
            title: self.title.clone(),
            description: self.description.clone(),
            author: self.author.clone(),
            image_url: self.image_url.clone(),
            language: self.language.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EpisodeRecord {
    pub id: i64,
    pub uuid: String,
    pub feed_id: i64,
    pub guid: String,
    pub download_url: String,
    pub title: String,
    pub description: Option<String>,
    pub release_date: Option<DateTime<Utc>>,
    pub duration_secs: Option<f64>,
    pub image_url: Option<String>,
    pub season: Option<u32>,
    pub episode_number: Option<u32>,
    pub status: EpisodeStatus,
    pub processing_failed: bool,
    pub audio_path: Option<String>,
    pub processed_audio_path: Option<String>,
    pub processed_duration_secs: Option<f64>,
    pub transcript: Option<Transcript>,
    pub ad_ranges: Option<Vec<TimeRange>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<&EpisodeRecord> for ExistingEpisode {
    fn from(value: &EpisodeRecord) -> Self {
        ExistingEpisode {
            id: value.id,
            uuid: value.uuid.clone(),
            guid: value.guid.clone(),
            download_url: value.download_url.clone(),
            title: value.title.clone(),
            description: value.description.clone(),
            release_date: value.release_date,
            duration_secs: value.duration_secs,
            image_url: value.image_url.clone(),
            season: value.season,
            episode_number: value.episode_number,
            has_processed_audio: value.processed_audio_path.is_some(),
            status: value.status,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct JobRecord {
    pub id: String,
    pub episode_id: i64,
    pub status: JobStatus,
    pub attempts: u32,
    pub max_attempts: u32,
    pub progress: f64,
    pub stage_progress: f64,
    pub step: Option<String>,
    pub skipped_stages: Vec<String>,
    pub error: Option<String>,
    pub available_at: DateTime<Utc>,
    pub lease_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogPodcast {
    pub id: String,
    pub title: String,
    pub author: String,
    pub category: Option<String>,
    pub episode_count: Option<u32>,
    pub image_url: Option<String>,
    pub feed_url: String,
    pub release_date: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AdminAccount {
    pub username: String,
    pub password_hash: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewSession {
    pub token_hash: String,
    pub username: String,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewOidcFlow {
    pub state: String,
    pub nonce: String,
    pub pkce_verifier: String,
    pub redirect_to: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OidcFlowRecord {
    pub state: String,
    pub nonce: String,
    pub pkce_verifier: String,
    pub redirect_to: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewFeedToken {
    pub feed_id: Option<i64>,
    pub token_hash: String,
    pub label: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeedTokenRecord {
    pub id: i64,
    pub feed_id: Option<i64>,
    pub label: Option<String>,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
}

#[derive(Clone)]
pub struct Store {
    pool: SqlitePool,
}

impl Store {
    pub async fn connect(path: &Path) -> Result<Self, StoreError> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .ok()
            .map(|_| {
                SqliteConnectOptions::new()
                    .filename(path)
                    .create_if_missing(true)
                    .journal_mode(SqliteJournalMode::Wal)
                    .synchronous(SqliteSynchronous::Normal)
                    .busy_timeout(StdDuration::from_secs(5))
                    .foreign_keys(true)
            })
            .ok_or_else(|| StoreError::Data("invalid database path".to_string()))?;
        Self::connect_with(options).await
    }

    pub async fn connect_in_memory() -> Result<Self, StoreError> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|e| StoreError::Data(e.to_string()))?
            .foreign_keys(true);
        Self::connect_with(options).await
    }

    async fn connect_with(options: SqliteConnectOptions) -> Result<Self, StoreError> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self { pool })
    }


    // ---- podcast catalog cache ----

    pub async fn record_catalog_search(
        &self,
        query: &str,
        podcasts: &[CatalogPodcast],
        now: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await?;
        for podcast in podcasts {
            sqlx::query(
                "INSERT INTO podcast_cache \
                 (id, title, author, category, episode_count, image_url, feed_url, \
                  release_date, updated_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT(id) DO UPDATE SET title = excluded.title, author = excluded.author, \
                 category = excluded.category, episode_count = excluded.episode_count, \
                 image_url = excluded.image_url, feed_url = excluded.feed_url, \
                 release_date = excluded.release_date, updated_at = excluded.updated_at",
            )
            .bind(&podcast.id)
            .bind(&podcast.title)
            .bind(&podcast.author)
            .bind(&podcast.category)
            .bind(podcast.episode_count.map(i64::from))
            .bind(&podcast.image_url)
            .bind(&podcast.feed_url)
            .bind(&podcast.release_date)
            .bind(fmt_ts(now))
            .execute(&mut *tx)
            .await?;
            sqlx::query("DELETE FROM podcast_cache_fts WHERE id = ?")
                .bind(&podcast.id)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT INTO podcast_cache_fts (id, title, author, category) VALUES (?, ?, ?, ?)",
            )
            .bind(&podcast.id)
            .bind(&podcast.title)
            .bind(&podcast.author)
            .bind(podcast.category.as_deref().unwrap_or(""))
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO podcast_searches (query, fetched_at) VALUES (?, ?) \
             ON CONFLICT(query) DO UPDATE SET fetched_at = excluded.fetched_at",
        )
        .bind(query)
        .bind(fmt_ts(now))
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM podcast_search_items WHERE query = ?")
            .bind(query)
            .execute(&mut *tx)
            .await?;
        for (position, podcast) in podcasts.iter().enumerate() {
            sqlx::query(
                "INSERT OR REPLACE INTO podcast_search_items (query, podcast_id, position) \
                 VALUES (?, ?, ?)",
            )
            .bind(query)
            .bind(&podcast.id)
            .bind(position as i64)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn catalog_search_fetched_at(
        &self,
        query: &str,
    ) -> Result<Option<DateTime<Utc>>, StoreError> {
        let row = sqlx::query("SELECT fetched_at FROM podcast_searches WHERE query = ?")
            .bind(query)
            .fetch_optional(&self.pool)
            .await?;
        row.map(|row| parse_ts(&row.get::<String, _>("fetched_at")))
            .transpose()
    }

    pub async fn search_cached_catalog(
        &self,
        query: &str,
        limit: u32,
    ) -> Result<Vec<CatalogPodcast>, StoreError> {
        let Some(matched) = fts_query(query) else {
            return Ok(Vec::new());
        };
        let rows = sqlx::query(
            "SELECT p.id, p.title, p.author, p.category, p.episode_count, p.image_url, p.feed_url, \
                    p.release_date \
             FROM podcast_cache_fts f JOIN podcast_cache p ON p.id = f.id \
             WHERE podcast_cache_fts MATCH ? ORDER BY rank LIMIT ?",
        )
        .bind(matched)
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(catalog_podcast_from_row).collect()
    }

    pub async fn list_cached_catalog_search(
        &self,
        query: &str,
        limit: u32,
    ) -> Result<Vec<CatalogPodcast>, StoreError> {
        let rows = sqlx::query(
            "SELECT p.id, p.title, p.author, p.category, p.episode_count, p.image_url, p.feed_url, \
                    p.release_date \
             FROM podcast_search_items i JOIN podcast_cache p ON p.id = i.podcast_id \
             WHERE i.query = ? ORDER BY i.position LIMIT ?",
        )
        .bind(query)
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;
        rows.iter().map(catalog_podcast_from_row).collect()
    }

    pub async fn get_cached_catalog_podcast(
        &self,
        id: &str,
    ) -> Result<Option<CatalogPodcast>, StoreError> {
        let row = sqlx::query(
            "SELECT p.id, p.title, p.author, p.category, p.episode_count, p.image_url, p.feed_url, \
                    p.release_date \
             FROM podcast_cache p WHERE p.id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        row.as_ref().map(catalog_podcast_from_row).transpose()
    }

    // ---- settings ----

    pub async fn get_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        let row = sqlx::query("SELECT value FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| r.get::<String, _>("value")))
    }

    pub async fn set_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO settings (key, value, updated_at) VALUES (?, ?, ?) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        )
        .bind(key)
        .bind(value)
        .bind(fmt_ts(Utc::now()))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_admin(&self) -> Result<Option<AdminAccount>, StoreError> {
        let username = self.get_setting("auth.admin_username").await?;
        let password_hash = self.get_setting("auth.admin_password_hash").await?;
        Ok(match (username, password_hash) {
            (Some(username), Some(password_hash)) => Some(AdminAccount {
                username,
                password_hash,
            }),
            _ => None,
        })
    }

    pub async fn set_admin(&self, username: &str, password_hash: &str) -> Result<(), StoreError> {
        self.set_setting("auth.admin_username", username).await?;
        self.set_setting("auth.admin_password_hash", password_hash)
            .await
    }

    // ---- feeds ----

    pub async fn insert_feed(
        &self,
        feed: &NewFeed,
        now: DateTime<Utc>,
    ) -> Result<FeedRecord, StoreError> {
        let uuid = uuid::Uuid::new_v4().to_string();
        let now_s = fmt_ts(now);
        sqlx::query(
            "INSERT INTO feeds (uuid, title, description, author, rss_url, image_url, language, \
             title_exclude, auto_clean_new_episodes, last_changed_at, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&uuid)
        .bind(&feed.title)
        .bind(&feed.description)
        .bind(&feed.author)
        .bind(&feed.rss_url)
        .bind(&feed.image_url)
        .bind(&feed.language)
        .bind(&feed.title_exclude)
        .bind(feed.auto_clean_new_episodes.map(|b| b as i64))
        .bind(&now_s)
        .bind(&now_s)
        .execute(&self.pool)
        .await?;
        let row = sqlx::query(
            "SELECT id FROM feeds WHERE rss_url = ?",
        )
        .bind(&feed.rss_url)
        .fetch_one(&self.pool)
        .await?;
        let id: i64 = row.get("id");
        self.get_feed(id)
            .await?
            .ok_or_else(|| StoreError::Data("inserted feed not found".to_string()))
    }

    pub async fn get_feed(&self, id: i64) -> Result<Option<FeedRecord>, StoreError> {
        let row = sqlx::query_as::<_, FeedRow>("SELECT * FROM feeds WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(FeedRecord::try_from).transpose()
    }

    pub async fn get_feed_by_uuid(&self, uuid: &str) -> Result<Option<FeedRecord>, StoreError> {
        let row = sqlx::query_as::<_, FeedRow>("SELECT * FROM feeds WHERE uuid = ?")
            .bind(uuid)
            .fetch_optional(&self.pool)
            .await?;
        row.map(FeedRecord::try_from).transpose()
    }

    pub async fn get_feed_by_url(&self, rss_url: &str) -> Result<Option<FeedRecord>, StoreError> {
        let row = sqlx::query_as::<_, FeedRow>("SELECT * FROM feeds WHERE rss_url = ?")
            .bind(rss_url)
            .fetch_optional(&self.pool)
            .await?;
        row.map(FeedRecord::try_from).transpose()
    }

    pub async fn list_feeds(&self) -> Result<Vec<FeedRecord>, StoreError> {
        let rows = sqlx::query_as::<_, FeedRow>("SELECT * FROM feeds ORDER BY id ASC")
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter().map(FeedRecord::try_from).collect()
    }

    pub async fn update_feed_meta(
        &self,
        id: i64,
        meta: &FeedMeta,
        content_changed: bool,
        now: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        if content_changed {
            sqlx::query(
                "UPDATE feeds SET title = ?, description = ?, author = ?, image_url = ?, \
                 language = ?, last_changed_at = ? WHERE id = ?",
            )
            .bind(&meta.title)
            .bind(&meta.description)
            .bind(&meta.author)
            .bind(&meta.image_url)
            .bind(&meta.language)
            .bind(fmt_ts(now))
            .bind(id)
            .execute(&self.pool)
            .await?;
        } else {
            sqlx::query(
                "UPDATE feeds SET title = ?, description = ?, author = ?, image_url = ?, \
                 language = ? WHERE id = ?",
            )
            .bind(&meta.title)
            .bind(&meta.description)
            .bind(&meta.author)
            .bind(&meta.image_url)
            .bind(&meta.language)
            .bind(id)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    pub async fn update_feed_fetch_state(
        &self,
        id: i64,
        etag: Option<&str>,
        last_modified: Option<&str>,
        fetched_at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "UPDATE feeds SET etag = ?, last_modified = ?, last_fetched_at = ? WHERE id = ?",
        )
        .bind(etag)
        .bind(last_modified)
        .bind(fmt_ts(fetched_at))
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn touch_feed(&self, id: i64, now: DateTime<Utc>) -> Result<(), StoreError> {
        sqlx::query("UPDATE feeds SET last_changed_at = ? WHERE id = ?")
            .bind(fmt_ts(now))
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_feed(&self, id: i64) -> Result<bool, StoreError> {
        let result = sqlx::query("DELETE FROM feeds WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    // ---- episodes ----

    pub async fn insert_episode(
        &self,
        feed_id: i64,
        uuid: &str,
        episode: &EpisodeInput,
    ) -> Result<EpisodeRecord, StoreError> {
        let now = fmt_ts(Utc::now());
        let result = sqlx::query(
            "INSERT INTO episodes (uuid, feed_id, guid, download_url, title, description, \
             release_date, duration_secs, image_url, season, episode_number, status, created_at, \
             updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'idle', ?, ?)",
        )
        .bind(uuid)
        .bind(feed_id)
        .bind(&episode.guid)
        .bind(&episode.download_url)
        .bind(&episode.title)
        .bind(&episode.description)
        .bind(episode.release_date.map(fmt_ts))
        .bind(episode.duration_secs)
        .bind(&episode.image_url)
        .bind(episode.season)
        .bind(episode.episode_number)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await?;
        self.get_episode(result.last_insert_rowid() as i64)
            .await?
            .ok_or_else(|| StoreError::Data("inserted episode not found".to_string()))
    }

    pub async fn get_episode(&self, id: i64) -> Result<Option<EpisodeRecord>, StoreError> {
        let row = sqlx::query_as::<_, EpisodeRow>("SELECT * FROM episodes WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(EpisodeRecord::try_from).transpose()
    }

    pub async fn get_episode_by_uuid(&self, uuid: &str) -> Result<Option<EpisodeRecord>, StoreError> {
        let row = sqlx::query_as::<_, EpisodeRow>("SELECT * FROM episodes WHERE uuid = ?")
            .bind(uuid)
            .fetch_optional(&self.pool)
            .await?;
        row.map(EpisodeRecord::try_from).transpose()
    }

    pub async fn list_episodes(&self, feed_id: i64) -> Result<Vec<EpisodeRecord>, StoreError> {
        let rows = sqlx::query_as::<_, EpisodeRow>(
            "SELECT * FROM episodes WHERE feed_id = ? \
             ORDER BY (release_date IS NULL) ASC, release_date DESC, id DESC",
        )
        .bind(feed_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(EpisodeRecord::try_from).collect()
    }

    pub async fn update_episode_from_input(
        &self,
        id: i64,
        episode: &EpisodeInput,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "UPDATE episodes SET guid = ?, download_url = ?, title = ?, description = ?, \
             release_date = ?, duration_secs = ?, image_url = ?, season = ?, episode_number = ?, \
             updated_at = ? WHERE id = ?",
        )
        .bind(&episode.guid)
        .bind(&episode.download_url)
        .bind(&episode.title)
        .bind(&episode.description)
        .bind(episode.release_date.map(fmt_ts))
        .bind(episode.duration_secs)
        .bind(&episode.image_url)
        .bind(episode.season)
        .bind(episode.episode_number)
        .bind(fmt_ts(Utc::now()))
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn set_episode_status(
        &self,
        id: i64,
        status: EpisodeStatus,
    ) -> Result<(), StoreError> {
        sqlx::query("UPDATE episodes SET status = ?, updated_at = ? WHERE id = ?")
            .bind(status.as_str())
            .bind(fmt_ts(Utc::now()))
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn save_episode_result(
        &self,
        id: i64,
        processed_audio_path: &str,
        processed_duration_secs: f64,
        transcript: &Transcript,
        ad_ranges: &[TimeRange],
    ) -> Result<(), StoreError> {
        let transcript_json =
            serde_json::to_string(transcript).map_err(|e| StoreError::Data(e.to_string()))?;
        let ad_ranges_json =
            serde_json::to_string(ad_ranges).map_err(|e| StoreError::Data(e.to_string()))?;
        sqlx::query(
            "UPDATE episodes SET processed_audio_path = ?, processed_duration_secs = ?, \
             transcript_json = ?, ad_ranges_json = ?, processing_failed = 0, status = 'ready', \
             updated_at = ? WHERE id = ?",
        )
        .bind(processed_audio_path)
        .bind(processed_duration_secs)
        .bind(transcript_json)
        .bind(ad_ranges_json)
        .bind(fmt_ts(Utc::now()))
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ---- jobs ----

    pub async fn enqueue_job(
        &self,
        episode_id: i64,
        max_attempts: u32,
        now: DateTime<Utc>,
    ) -> Result<JobRecord, StoreError> {
        let mut tx = self.pool.begin().await?;
        let existing = sqlx::query_as::<_, JobRow>(
            "SELECT * FROM jobs WHERE episode_id = ? AND status IN ('queued', 'running') LIMIT 1",
        )
        .bind(episode_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(row) = existing {
            tx.commit().await?;
            return JobRecord::try_from(row);
        }

        let id = uuid::Uuid::new_v4().to_string();
        let now_s = fmt_ts(now);
        sqlx::query(
            "INSERT INTO jobs (id, episode_id, status, attempts, max_attempts, progress, \
             available_at, created_at, updated_at) VALUES (?, ?, 'queued', 0, ?, 0, ?, ?, ?)",
        )
        .bind(&id)
        .bind(episode_id)
        .bind(max_attempts)
        .bind(&now_s)
        .bind(&now_s)
        .bind(&now_s)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE episodes SET status = 'queued', updated_at = ? WHERE id = ?")
            .bind(&now_s)
            .bind(episode_id)
            .execute(&mut *tx)
            .await?;
        let row = sqlx::query_as::<_, JobRow>("SELECT * FROM jobs WHERE id = ?")
            .bind(&id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        JobRecord::try_from(row)
    }

    pub async fn claim_next_job(
        &self,
        now: DateTime<Utc>,
        lease_secs: u64,
    ) -> Result<Option<JobRecord>, StoreError> {
        let now_s = fmt_ts(now);
        let mut tx = self.pool.begin().await?;
        let candidate = sqlx::query_as::<_, JobRow>(
            "SELECT * FROM jobs WHERE (status = 'queued' AND available_at <= ?) \
             OR (status = 'running' AND lease_until IS NOT NULL AND lease_until <= ?) \
             ORDER BY available_at ASC, created_at ASC LIMIT 1",
        )
        .bind(&now_s)
        .bind(&now_s)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = candidate else {
            tx.commit().await?;
            return Ok(None);
        };

        let attempts = row.attempts.saturating_add(1);
        let lease_until = fmt_ts(now + chrono::Duration::seconds(lease_secs as i64));
        sqlx::query(
            "UPDATE jobs SET status = 'running', attempts = ?, lease_until = ?, updated_at = ? \
             WHERE id = ?",
        )
        .bind(attempts)
        .bind(&lease_until)
        .bind(&now_s)
        .bind(&row.id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE episodes SET status = 'processing', updated_at = ? WHERE id = ?")
            .bind(&now_s)
            .bind(row.episode_id)
            .execute(&mut *tx)
            .await?;
        let updated = sqlx::query_as::<_, JobRow>("SELECT * FROM jobs WHERE id = ?")
            .bind(&row.id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        JobRecord::try_from(updated).map(Some)
    }

    pub async fn update_job_progress(
        &self,
        job_id: &str,
        progress: f64,
        step: &str,
    ) -> Result<(), StoreError> {
        sqlx::query("UPDATE jobs SET progress = ?, step = ? WHERE id = ?")
            .bind(progress)
            .bind(step)
            .bind(job_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn update_job_stage(
        &self,
        job_id: &str,
        progress: f64,
        step: &str,
        stage_progress: f64,
        skipped_stages: &[String],
        now: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let skipped_json = serde_json::to_string(skipped_stages)
            .map_err(|e| StoreError::Data(format!("invalid skipped stages: {e}")))?;
        sqlx::query(
            "UPDATE jobs SET progress = ?, step = ?, stage_progress = ?, skipped_stages = ?, \
             updated_at = ? WHERE id = ?",
        )
        .bind(progress.clamp(0.0, 100.0))
        .bind(step)
        .bind(stage_progress.clamp(0.0, 100.0))
        .bind(skipped_json)
        .bind(fmt_ts(now))
        .bind(job_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn complete_job(&self, job_id: &str, now: DateTime<Utc>) -> Result<(), StoreError> {
        let now_s = fmt_ts(now);
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query("SELECT episode_id FROM jobs WHERE id = ?")
            .bind(job_id)
            .fetch_optional(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE jobs SET status = 'succeeded', progress = 100, stage_progress = 100, \
             step = 'done', error = NULL, lease_until = NULL, updated_at = ? WHERE id = ?",
        )
        .bind(&now_s)
        .bind(job_id)
        .execute(&mut *tx)
        .await?;
        if let Some(row) = row {
            let episode_id: i64 = row.get("episode_id");
            sqlx::query("UPDATE episodes SET status = 'ready', updated_at = ? WHERE id = ?")
                .bind(&now_s)
                .bind(episode_id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn fail_job(
        &self,
        job_id: &str,
        error: &str,
        now: DateTime<Utc>,
        policy: &RetryPolicy,
    ) -> Result<JobRecord, StoreError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as::<_, JobRow>("SELECT * FROM jobs WHERE id = ?")
            .bind(job_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| StoreError::Data(format!("job not found: {job_id}")))?;
        let now_s = fmt_ts(now);

        if should_retry(row.attempts.max(0) as u32, row.max_attempts.max(0) as u32) {
            let delay = retry_delay_secs(row.attempts.max(0) as u32, policy);
            let available_at = fmt_ts(now + chrono::Duration::seconds(delay as i64));
            sqlx::query(
                "UPDATE jobs SET status = 'queued', error = ?, available_at = ?, lease_until = NULL, \
                 updated_at = ? WHERE id = ?",
            )
            .bind(error)
            .bind(&available_at)
            .bind(&now_s)
            .bind(job_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE episodes SET status = 'queued', updated_at = ? WHERE id = ?")
                .bind(&now_s)
                .bind(row.episode_id)
                .execute(&mut *tx)
                .await?;
        } else {
            sqlx::query(
                "UPDATE jobs SET status = 'failed', error = ?, lease_until = NULL, updated_at = ? \
                 WHERE id = ?",
            )
            .bind(error)
            .bind(&now_s)
            .bind(job_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE episodes SET status = 'failed', updated_at = ? WHERE id = ?")
                .bind(&now_s)
                .bind(row.episode_id)
                .execute(&mut *tx)
                .await?;
        }
        let updated = sqlx::query_as::<_, JobRow>("SELECT * FROM jobs WHERE id = ?")
            .bind(job_id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        JobRecord::try_from(updated)
    }

    pub async fn cancel_job(&self, job_id: &str, now: DateTime<Utc>) -> Result<bool, StoreError> {
        let now_s = fmt_ts(now);
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query("SELECT episode_id, status FROM jobs WHERE id = ?")
            .bind(job_id)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(row) = row else {
            tx.commit().await?;
            return Ok(false);
        };
        let status: String = row.get("status");
        if JobStatus::parse(&status).is_none_or(|s| !s.is_active()) {
            tx.commit().await?;
            return Ok(false);
        }
        let episode_id: i64 = row.get("episode_id");
        sqlx::query(
            "UPDATE jobs SET status = 'cancelled', lease_until = NULL, updated_at = ? WHERE id = ?",
        )
        .bind(&now_s)
        .bind(job_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE episodes SET status = CASE WHEN processed_audio_path IS NOT NULL \
             THEN 'ready' ELSE 'idle' END, updated_at = ? WHERE id = ?",
        )
        .bind(&now_s)
        .bind(episode_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn get_job(&self, id: &str) -> Result<Option<JobRecord>, StoreError> {
        let row = sqlx::query_as::<_, JobRow>("SELECT * FROM jobs WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(JobRecord::try_from).transpose()
    }

    pub async fn list_jobs(&self, limit: u32) -> Result<Vec<JobRecord>, StoreError> {
        let rows = sqlx::query_as::<_, JobRow>(
            "SELECT * FROM jobs ORDER BY created_at DESC, id DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(JobRecord::try_from).collect()
    }

    // ---- sessions ----

    pub async fn create_session(&self, session: &NewSession) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO sessions (token_hash, username, expires_at, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(&session.token_hash)
        .bind(&session.username)
        .bind(fmt_ts(session.expires_at))
        .bind(fmt_ts(session.created_at))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn get_session_username(
        &self,
        token_hash: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<String>, StoreError> {
        let row = sqlx::query("SELECT username, expires_at FROM sessions WHERE token_hash = ?")
            .bind(token_hash)
            .fetch_optional(&self.pool)
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let expires_at = parse_ts(&row.get::<String, _>("expires_at"))?;
        if now < expires_at {
            Ok(Some(row.get("username")))
        } else {
            Ok(None)
        }
    }

    pub async fn delete_session(&self, token_hash: &str) -> Result<(), StoreError> {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(token_hash)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ---- oidc flows ----

    pub async fn create_oidc_flow(&self, flow: &NewOidcFlow) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO oidc_flows (state, nonce, pkce_verifier, redirect_to, created_at, \
             expires_at) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&flow.state)
        .bind(&flow.nonce)
        .bind(&flow.pkce_verifier)
        .bind(&flow.redirect_to)
        .bind(fmt_ts(flow.created_at))
        .bind(fmt_ts(flow.expires_at))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn take_oidc_flow(
        &self,
        state: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<OidcFlowRecord>, StoreError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query_as::<_, OidcFlowRow>("SELECT * FROM oidc_flows WHERE state = ?")
            .bind(state)
            .fetch_optional(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM oidc_flows WHERE state = ?")
            .bind(state)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let record = OidcFlowRecord::try_from(row)?;
        if now < record.expires_at {
            Ok(Some(record))
        } else {
            Ok(None)
        }
    }

    // ---- feed tokens ----

    pub async fn create_feed_token(&self, token: &NewFeedToken) -> Result<i64, StoreError> {
        let result = sqlx::query(
            "INSERT INTO feed_tokens (feed_id, token_hash, label, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(token.feed_id)
        .bind(&token.token_hash)
        .bind(&token.label)
        .bind(fmt_ts(token.created_at))
        .execute(&self.pool)
        .await?;
        Ok(result.last_insert_rowid())
    }

    pub async fn verify_feed_token(
        &self,
        token_hash: &str,
        now: DateTime<Utc>,
    ) -> Result<Option<FeedTokenRecord>, StoreError> {
        let row = sqlx::query_as::<_, FeedTokenRow>(
            "SELECT * FROM feed_tokens WHERE token_hash = ? AND revoked_at IS NULL",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let now_s = fmt_ts(now);
        sqlx::query("UPDATE feed_tokens SET last_used_at = ? WHERE id = ?")
            .bind(&now_s)
            .bind(row.id)
            .execute(&self.pool)
            .await?;
        let mut record = FeedTokenRecord::try_from(row)?;
        record.last_used_at = Some(now);
        Ok(Some(record))
    }

    pub async fn revoke_feed_token(
        &self,
        id: i64,
        now: DateTime<Utc>,
    ) -> Result<bool, StoreError> {
        let result = sqlx::query(
            "UPDATE feed_tokens SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL",
        )
        .bind(fmt_ts(now))
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }
}

fn fts_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| format!("\"{}\"*", token.to_lowercase()))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

fn catalog_podcast_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<CatalogPodcast, StoreError> {
    Ok(CatalogPodcast {
        id: row.get("id"),
        title: row.get("title"),
        author: row.get("author"),
        category: row.get("category"),
        episode_count: row.get::<Option<i64>, _>("episode_count").map(|count| count.max(0) as u32),
        image_url: row.get("image_url"),
        feed_url: row.get("feed_url"),
        release_date: row.get("release_date"),
    })
}

fn fmt_ts(ts: DateTime<Utc>) -> String {
    ts.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse_ts(raw: &str) -> Result<DateTime<Utc>, StoreError> {
    DateTime::parse_from_rfc3339(raw)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| StoreError::Data(format!("invalid timestamp {raw:?}: {e}")))
}

fn parse_opt_ts(raw: Option<String>) -> Result<Option<DateTime<Utc>>, StoreError> {
    raw.map(|s| parse_ts(&s)).transpose()
}

#[derive(sqlx::FromRow)]
struct FeedRow {
    id: i64,
    uuid: String,
    title: String,
    description: Option<String>,
    author: Option<String>,
    rss_url: String,
    image_url: Option<String>,
    language: Option<String>,
    title_exclude: Option<String>,
    auto_clean_new_episodes: Option<i64>,
    last_fetched_at: Option<String>,
    last_changed_at: String,
    etag: Option<String>,
    last_modified: Option<String>,
    created_at: String,
}

impl TryFrom<FeedRow> for FeedRecord {
    type Error = StoreError;

    fn try_from(row: FeedRow) -> Result<Self, Self::Error> {
        Ok(FeedRecord {
            id: row.id,
            uuid: row.uuid,
            title: row.title,
            description: row.description,
            author: row.author,
            rss_url: row.rss_url,
            image_url: row.image_url,
            language: row.language,
            title_exclude: row.title_exclude,
            auto_clean_new_episodes: row.auto_clean_new_episodes.map(|v| v != 0),
            last_fetched_at: parse_opt_ts(row.last_fetched_at)?,
            last_changed_at: parse_ts(&row.last_changed_at)?,
            etag: row.etag,
            last_modified: row.last_modified,
            created_at: parse_ts(&row.created_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct EpisodeRow {
    id: i64,
    uuid: String,
    feed_id: i64,
    guid: String,
    download_url: String,
    title: String,
    description: Option<String>,
    release_date: Option<String>,
    duration_secs: Option<f64>,
    image_url: Option<String>,
    season: Option<i64>,
    episode_number: Option<i64>,
    status: String,
    processing_failed: i64,
    audio_path: Option<String>,
    processed_audio_path: Option<String>,
    processed_duration_secs: Option<f64>,
    transcript_json: Option<String>,
    ad_ranges_json: Option<String>,
    created_at: String,
    updated_at: String,
}

impl TryFrom<EpisodeRow> for EpisodeRecord {
    type Error = StoreError;

    fn try_from(row: EpisodeRow) -> Result<Self, Self::Error> {
        let transcript = row
            .transcript_json
            .map(|raw| serde_json::from_str::<Transcript>(&raw))
            .transpose()
            .map_err(|e| StoreError::Data(format!("invalid transcript JSON: {e}")))?;
        let ad_ranges = row
            .ad_ranges_json
            .map(|raw| serde_json::from_str::<Vec<TimeRange>>(&raw))
            .transpose()
            .map_err(|e| StoreError::Data(format!("invalid ad ranges JSON: {e}")))?;
        let status = EpisodeStatus::parse(&row.status)
            .ok_or_else(|| StoreError::Data(format!("invalid episode status: {}", row.status)))?;
        Ok(EpisodeRecord {
            id: row.id,
            uuid: row.uuid,
            feed_id: row.feed_id,
            guid: row.guid,
            download_url: row.download_url,
            title: row.title,
            description: row.description,
            release_date: parse_opt_ts(row.release_date)?,
            duration_secs: row.duration_secs,
            image_url: row.image_url,
            season: row.season.and_then(|v| u32::try_from(v).ok()),
            episode_number: row.episode_number.and_then(|v| u32::try_from(v).ok()),
            status,
            processing_failed: row.processing_failed != 0,
            audio_path: row.audio_path,
            processed_audio_path: row.processed_audio_path,
            processed_duration_secs: row.processed_duration_secs,
            transcript,
            ad_ranges,
            created_at: parse_ts(&row.created_at)?,
            updated_at: parse_ts(&row.updated_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct JobRow {
    id: String,
    episode_id: i64,
    status: String,
    attempts: i64,
    max_attempts: i64,
    progress: f64,
    stage_progress: f64,
    step: Option<String>,
    skipped_stages: String,
    error: Option<String>,
    available_at: String,
    lease_until: Option<String>,
    created_at: String,
    updated_at: String,
}

impl TryFrom<JobRow> for JobRecord {
    type Error = StoreError;

    fn try_from(row: JobRow) -> Result<Self, Self::Error> {
        let status = JobStatus::parse(&row.status)
            .ok_or_else(|| StoreError::Data(format!("invalid job status: {}", row.status)))?;
        Ok(JobRecord {
            id: row.id,
            episode_id: row.episode_id,
            status,
            attempts: row.attempts.max(0) as u32,
            max_attempts: row.max_attempts.max(0) as u32,
            progress: row.progress,
            stage_progress: row.stage_progress,
            step: row.step,
            skipped_stages: serde_json::from_str::<Vec<String>>(&row.skipped_stages)
                .map_err(|e| StoreError::Data(format!("invalid skipped stages JSON: {e}")))?,
            error: row.error,
            available_at: parse_ts(&row.available_at)?,
            lease_until: parse_opt_ts(row.lease_until)?,
            created_at: parse_ts(&row.created_at)?,
            updated_at: parse_ts(&row.updated_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct OidcFlowRow {
    state: String,
    nonce: String,
    pkce_verifier: String,
    redirect_to: Option<String>,
    created_at: String,
    expires_at: String,
}

impl TryFrom<OidcFlowRow> for OidcFlowRecord {
    type Error = StoreError;

    fn try_from(row: OidcFlowRow) -> Result<Self, Self::Error> {
        Ok(OidcFlowRecord {
            state: row.state,
            nonce: row.nonce,
            pkce_verifier: row.pkce_verifier,
            redirect_to: row.redirect_to,
            created_at: parse_ts(&row.created_at)?,
            expires_at: parse_ts(&row.expires_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
struct FeedTokenRow {
    id: i64,
    feed_id: Option<i64>,
    #[allow(dead_code)]
    token_hash: String,
    label: Option<String>,
    created_at: String,
    revoked_at: Option<String>,
    last_used_at: Option<String>,
}

impl TryFrom<FeedTokenRow> for FeedTokenRecord {
    type Error = StoreError;

    fn try_from(row: FeedTokenRow) -> Result<Self, Self::Error> {
        Ok(FeedTokenRecord {
            id: row.id,
            feed_id: row.feed_id,
            label: row.label,
            created_at: parse_ts(&row.created_at)?,
            revoked_at: parse_opt_ts(row.revoked_at)?,
            last_used_at: parse_opt_ts(row.last_used_at)?,
        })
    }
}
