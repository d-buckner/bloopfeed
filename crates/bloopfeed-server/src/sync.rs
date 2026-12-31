use std::sync::Arc;

use async_trait::async_trait;
use bloopfeed_core::config::ProcessingConfig;
use bloopfeed_core::feed::{plan_feed_sync, EpisodeInput, ExistingEpisode, FeedMeta, SyncPolicy};
use bloopfeed_core::rss::ParsedFeed;
use bloopfeed_store::{FeedRecord, StoreError};
use thiserror::Error;
use url::Url;

use crate::api::AppState;

pub const DEFAULT_MAX_ATTEMPTS: u32 = 3;

#[derive(Debug, Clone)]
pub struct FetchedFeed {
    pub not_modified: bool,
    pub feed: Option<ParsedFeed>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

#[async_trait]
pub trait FeedFetcher: Send + Sync {
    async fn fetch(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<FetchedFeed, String>;
}

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("invalid RSS URL: {0}")]
    InvalidUrl(String),
    #[error("feed not found")]
    NotFound,
    #[error("upstream feed error: {0}")]
    Upstream(String),
    #[error("store error: {0}")]
    Store(#[from] StoreError),
}

fn validate_url(raw: &str) -> Result<Url, SyncError> {
    let url = Url::parse(raw.trim()).map_err(|e| SyncError::InvalidUrl(e.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(SyncError::InvalidUrl(
            "URL must use http or https".to_string(),
        ));
    }
    Ok(url)
}

fn policy_for(feed: &FeedRecord, config: &ProcessingConfig) -> SyncPolicy {
    SyncPolicy {
        auto_whitelist_new: feed
            .auto_whitelist_new_episodes
            .unwrap_or(config.auto_whitelist_new_episodes),
        archive_episodes_to_whitelist: config.archive_episodes_to_whitelist,
        title_excludes: feed.title_exclude.clone().unwrap_or_default(),
    }
}

async fn insert_new_episode(
    state: &AppState,
    feed_id: i64,
    episode: &EpisodeInput,
    whitelisted: bool,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<(), SyncError> {
    let uuid = uuid::Uuid::new_v4().to_string();
    let record = state
        .store
        .insert_episode(feed_id, &uuid, episode, whitelisted)
        .await?;
    if whitelisted {
        state
            .store
            .enqueue_job(record.id, DEFAULT_MAX_ATTEMPTS, now)
            .await?;
    }
    Ok(())
}

pub async fn add_feed(
    state: &AppState,
    rss_url: &str,
) -> Result<(FeedRecord, bool), SyncError> {
    let trimmed = rss_url.trim();
    validate_url(trimmed)?;

    if let Some(existing) = state.store.get_feed_by_url(trimmed).await? {
        let feed = refresh_feed(state, existing.id).await?;
        return Ok((feed, false));
    }

    let fetched = state
        .feed_fetcher
        .fetch(trimmed, None, None)
        .await
        .map_err(SyncError::Upstream)?;
    if fetched.not_modified {
        return Err(SyncError::Upstream(
            "upstream returned 304 without a cached feed".to_string(),
        ));
    }
    let parsed = fetched
        .feed
        .ok_or_else(|| SyncError::Upstream("feed response had no feed".to_string()))?;
    let now = state.clock.now();
    let new_feed = bloopfeed_store::NewFeed {
        rss_url: trimmed.to_string(),
        title: parsed.title.clone(),
        description: parsed.description.clone(),
        author: parsed.author.clone(),
        image_url: parsed.image_url.clone(),
        language: parsed.language.clone(),
        title_exclude: None,
        auto_whitelist_new_episodes: None,
    };
    let feed = state.store.insert_feed(&new_feed, now).await?;
    let config = state.config.read().unwrap().processing.clone();
    let policy = policy_for(&feed, &config);
    let plan = plan_feed_sync(None, &feed.meta(), &[], &parsed.episodes, &policy);
    for new_episode in plan.new_episodes {
        insert_new_episode(
            state,
            feed.id,
            &new_episode.episode,
            new_episode.whitelisted,
            now,
        )
        .await?;
    }
    state
        .store
        .update_feed_fetch_state(
            feed.id,
            fetched.etag.as_deref(),
            fetched.last_modified.as_deref(),
            now,
        )
        .await?;
    let feed = state
        .store
        .get_feed(feed.id)
        .await?
        .ok_or(SyncError::NotFound)?;
    Ok((feed, true))
}

pub async fn refresh_feed(state: &AppState, feed_id: i64) -> Result<FeedRecord, SyncError> {
    let feed = state
        .store
        .get_feed(feed_id)
        .await?
        .ok_or(SyncError::NotFound)?;
    let fetched = state
        .feed_fetcher
        .fetch(&feed.rss_url, feed.etag.as_deref(), feed.last_modified.as_deref())
        .await
        .map_err(SyncError::Upstream)?;
    let now = state.clock.now();
    let etag = fetched.etag.as_deref().or(feed.etag.as_deref());
    let last_modified = fetched
        .last_modified
        .as_deref()
        .or(feed.last_modified.as_deref());
    state
        .store
        .update_feed_fetch_state(feed.id, etag, last_modified, now)
        .await?;

    if fetched.not_modified {
        return state
            .store
            .get_feed(feed.id)
            .await?
            .ok_or(SyncError::NotFound);
    }

    let parsed = fetched
        .feed
        .ok_or_else(|| SyncError::Upstream("feed response had no feed".to_string()))?;
    let config = state.config.read().unwrap().processing.clone();
    let policy = policy_for(&feed, &config);
    let existing = state.store.list_episodes(feed.id).await?;
    let existing_episodes: Vec<ExistingEpisode> = existing.iter().map(ExistingEpisode::from).collect();
    let incoming_meta = FeedMeta {
        title: parsed.title.clone(),
        description: parsed.description.clone(),
        author: parsed.author.clone(),
        image_url: parsed.image_url.clone(),
        language: parsed.language.clone(),
    };
    let plan = plan_feed_sync(
        Some(&feed.meta()),
        &incoming_meta,
        &existing_episodes,
        &parsed.episodes,
        &policy,
    );
    state
        .store
        .update_feed_meta(feed.id, &incoming_meta, false, now)
        .await?;
    if plan.changed() {
        state.store.touch_feed(feed.id, now).await?;
    }
    for new_episode in plan.new_episodes {
        insert_new_episode(
            state,
            feed.id,
            &new_episode.episode,
            new_episode.whitelisted,
            now,
        )
        .await?;
    }
    for update in plan.updated_episodes {
        state
            .store
            .update_episode_from_input(update.existing_id, &update.episode)
            .await?;
    }
    state
        .store
        .get_feed(feed.id)
        .await?
        .ok_or(SyncError::NotFound)
}

pub fn shared_fetcher(fetcher: Arc<dyn FeedFetcher>) -> Arc<dyn FeedFetcher> {
    fetcher
}
