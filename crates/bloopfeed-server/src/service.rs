//! One service layer for every client: HTTP handlers, the CLI, and MCP all
//! call these methods. `method_registry` is the single source of truth that
//! generates CLI commands and MCP tools from the same definitions.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};

use chrono::{DateTime, SecondsFormat, Utc};
use futures_util::future::BoxFuture;
use futures_util::FutureExt;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

use bloopfeed_core::auth::{generate_token, hash_token};
use bloopfeed_core::config::{Config, ProcessingConfig};
use bloopfeed_core::feed::{
    plan_feed_sync, select_backfill, Backfill, EpisodeInput, ExistingEpisode, FeedMeta, SyncPolicy,
};
use bloopfeed_store::{
    EpisodeRecord, FeedRecord, JobRecord, NewFeedToken, Store, StoreError,
};
use url::Url;

use crate::catalog::{ItunesCatalog, PodcastCatalog};
use crate::runtime::RuntimeFeedFetcher;
use crate::sync::{FeedFetcher, DEFAULT_MAX_ATTEMPTS};
use crate::{Clock, SystemClock};

pub const DEFAULT_JOB_LIMIT: u32 = 100;

#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Upstream(String),
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[derive(Clone)]
pub struct Service {
    pub store: Store,
    pub config: Arc<RwLock<Config>>,
    pub env: BTreeMap<String, String>,
    pub feed_fetcher: Arc<dyn FeedFetcher>,
    pub clock: Arc<dyn Clock>,
    /// Podcast search catalog. The HTTP state shares its cached catalog;
    /// `connect` builds a direct one for the CLI and stdio MCP server.
    pub catalog: Option<Arc<dyn PodcastCatalog>>,
}

impl Service {
    pub fn new(
        store: Store,
        config: Arc<RwLock<Config>>,
        env: BTreeMap<String, String>,
        feed_fetcher: Arc<dyn FeedFetcher>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            store,
            config,
            env,
            feed_fetcher,
            clock,
            catalog: None,
        }
    }

    /// Attaches a podcast catalog so `search_podcasts` can query it.
    pub fn with_catalog(mut self, catalog: Arc<dyn PodcastCatalog>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    // -- views ---------------------------------------------------------------

    pub async fn feed_summary(&self, feed: &FeedRecord) -> Result<FeedSummary, ServiceError> {
        let episodes = self.store.list_episodes(feed.id).await?;
        let ready_count = episodes
            .iter()
            .filter(|episode| episode.status == bloopfeed_core::feed::EpisodeStatus::Ready)
            .count();
        let base = self
            .config
            .read()
            .unwrap()
            .base_url
            .trim_end_matches('/')
            .to_string();
        Ok(FeedSummary {
            id: feed.id,
            uuid: feed.uuid.clone(),
            title: feed.title.clone(),
            description: feed.description.clone(),
            author: feed.author.clone(),
            image_url: feed.image_url.clone(),
            rss_url: feed.rss_url.clone(),
            feed_url: format!("{base}/feeds/{}/rss.xml", feed.uuid),
            episode_count: episodes.len(),
            ready_count,
            last_changed_at: fmt_ts(feed.last_changed_at),
        })
    }

    // -- feeds ---------------------------------------------------------------

    /// Searches the podcast catalog by name or topic. Each result carries the
    /// show id and the RSS feed URL that `add_feed` accepts.
    pub async fn search_podcasts(
        &self,
        query: &str,
    ) -> Result<Vec<bloopfeed_store::CatalogPodcast>, ServiceError> {
        let catalog = self
            .catalog
            .as_ref()
            .ok_or_else(|| ServiceError::Upstream("podcast search is not available".to_string()))?;
        catalog
            .search(query.trim())
            .await
            .map_err(ServiceError::Upstream)
    }

    pub async fn list_feeds(&self) -> Result<Vec<FeedSummary>, ServiceError> {
        let feeds = self.store.list_feeds().await?;
        let mut summaries = Vec::with_capacity(feeds.len());
        for feed in &feeds {
            summaries.push(self.feed_summary(feed).await?);
        }
        Ok(summaries)
    }

    /// Adds a feed and syncs its episodes. Returns the feed record and
    /// whether it was created (an existing URL refreshes instead).
    /// `backfill` selects which past episodes to clean now.
    pub async fn add_feed(
        &self,
        rss_url: &str,
        backfill: Backfill,
    ) -> Result<(FeedRecord, bool), ServiceError> {
        let trimmed = rss_url.trim();
        validate_url(trimmed)?;

        if let Some(existing) = self.store.get_feed_by_url(trimmed).await? {
            let feed = self.refresh_feed(existing.id).await?;
            self.enqueue_backfill(feed.id, backfill).await?;
            return Ok((feed, false));
        }

        let fetched = self
            .feed_fetcher
            .fetch(trimmed, None, None)
            .await
            .map_err(ServiceError::Upstream)?;
        if fetched.not_modified {
            return Err(ServiceError::Upstream(
                "upstream returned 304 without a cached feed".to_string(),
            ));
        }
        let parsed = fetched
            .feed
            .ok_or_else(|| ServiceError::Upstream("feed response had no feed".to_string()))?;
        let now = self.clock.now();
        let new_feed = bloopfeed_store::NewFeed {
            rss_url: trimmed.to_string(),
            title: parsed.title.clone(),
            description: parsed.description.clone(),
            author: parsed.author.clone(),
            image_url: parsed.image_url.clone(),
            language: parsed.language.clone(),
            title_exclude: None,
            auto_clean_new_episodes: None,
        };
        let feed = self.store.insert_feed(&new_feed, now).await?;
        let config = self.config.read().unwrap().processing.clone();
        let policy = policy_for(&feed, &config);
        let plan = plan_feed_sync(None, &feed.meta(), &[], &parsed.episodes, &policy);
        for new_episode in plan.new_episodes {
            self.insert_new_episode(feed.id, &new_episode.episode).await?;
        }
        self.store
            .update_feed_fetch_state(
                feed.id,
                fetched.etag.as_deref(),
                fetched.last_modified.as_deref(),
                now,
            )
            .await?;
        self.enqueue_backfill(feed.id, backfill).await?;
        let feed = self
            .store
            .get_feed(feed.id)
            .await?
            .ok_or_else(|| ServiceError::NotFound("feed not found".to_string()))?;
        Ok((feed, true))
    }

    pub async fn delete_feed(&self, id: i64) -> Result<bool, ServiceError> {
        Ok(self.store.delete_feed(id).await?)
    }

    /// Re-fetches a feed and syncs episodes. Returns the updated record.
    pub async fn refresh_feed(&self, feed_id: i64) -> Result<FeedRecord, ServiceError> {
        let feed = self
            .store
            .get_feed(feed_id)
            .await?
            .ok_or_else(|| ServiceError::NotFound("feed not found".to_string()))?;
        let fetched = self
            .feed_fetcher
            .fetch(
                &feed.rss_url,
                feed.etag.as_deref(),
                feed.last_modified.as_deref(),
            )
            .await
            .map_err(ServiceError::Upstream)?;
        let now = self.clock.now();
        let etag = fetched.etag.as_deref().or(feed.etag.as_deref());
        let last_modified = fetched
            .last_modified
            .as_deref()
            .or(feed.last_modified.as_deref());
        self.store
            .update_feed_fetch_state(feed.id, etag, last_modified, now)
            .await?;

        if fetched.not_modified {
            return self
                .store
                .get_feed(feed.id)
                .await?
                .ok_or_else(|| ServiceError::NotFound("feed not found".to_string()));
        }

        let parsed = fetched
            .feed
            .ok_or_else(|| ServiceError::Upstream("feed response had no feed".to_string()))?;
        let config = self.config.read().unwrap().processing.clone();
        let policy = policy_for(&feed, &config);
        let existing = self.store.list_episodes(feed.id).await?;
        let existing_episodes: Vec<ExistingEpisode> =
            existing.iter().map(ExistingEpisode::from).collect();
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
        self.store
            .update_feed_meta(feed.id, &incoming_meta, false, now)
            .await?;
        if plan.changed() {
            self.store.touch_feed(feed.id, now).await?;
        }
        for new_episode in plan.new_episodes {
            let record = self.insert_new_episode(feed.id, &new_episode.episode).await?;
            if new_episode.clean {
                self.store
                    .enqueue_job(record.id, DEFAULT_MAX_ATTEMPTS, now)
                    .await?;
            }
        }
        for update in plan.updated_episodes {
            self.store
                .update_episode_from_input(update.existing_id, &update.episode)
                .await?;
        }
        self.store
            .get_feed(feed.id)
            .await?
            .ok_or_else(|| ServiceError::NotFound("feed not found".to_string()))
    }

    async fn insert_new_episode(
        &self,
        feed_id: i64,
        episode: &EpisodeInput,
    ) -> Result<EpisodeRecord, ServiceError> {
        let uuid = uuid::Uuid::new_v4().to_string();
        Ok(self.store.insert_episode(feed_id, &uuid, episode).await?)
    }

    /// Enqueues jobs for the past episodes the backfill choice selects.
    async fn enqueue_backfill(
        &self,
        feed_id: i64,
        backfill: Backfill,
    ) -> Result<(), ServiceError> {
        if backfill == Backfill::None {
            return Ok(());
        }
        let feed = self
            .store
            .get_feed(feed_id)
            .await?
            .ok_or_else(|| ServiceError::NotFound("feed not found".to_string()))?;
        let episodes = self.store.list_episodes(feed_id).await?;
        let existing: Vec<ExistingEpisode> = episodes.iter().map(ExistingEpisode::from).collect();
        let excludes = feed.title_exclude.clone().unwrap_or_default();
        let now = self.clock.now();
        for id in select_backfill(&existing, backfill, &excludes) {
            self.store
                .enqueue_job(id, DEFAULT_MAX_ATTEMPTS, now)
                .await?;
        }
        Ok(())
    }

    // -- episodes ------------------------------------------------------------

    pub async fn list_episodes(&self, feed_id: i64) -> Result<Vec<EpisodeView>, ServiceError> {
        if self.store.get_feed(feed_id).await?.is_none() {
            return Err(ServiceError::NotFound("feed not found".to_string()));
        }
        let episodes = self.store.list_episodes(feed_id).await?;
        Ok(episodes.iter().map(episode_view).collect())
    }

    /// Enqueues a processing job for an episode.
    pub async fn process_episode(&self, episode_id: i64) -> Result<JobView, ServiceError> {
        let episode = self
            .store
            .get_episode(episode_id)
            .await?
            .ok_or_else(|| ServiceError::NotFound("episode not found".to_string()))?;
        let job = self
            .store
            .enqueue_job(episode.id, DEFAULT_MAX_ATTEMPTS, self.clock.now())
            .await?;
        Ok(job_view(&job, Some(&episode.title)))
    }

    // -- feed tokens ----------------------------------------------------------

    pub async fn create_feed_token(
        &self,
        feed_id: i64,
        label: Option<String>,
    ) -> Result<FeedTokenView, ServiceError> {
        let feed = self
            .store
            .get_feed(feed_id)
            .await?
            .ok_or_else(|| ServiceError::NotFound("feed not found".to_string()))?;
        let token = generate_token();
        let now = self.clock.now();
        let token_id = self
            .store
            .create_feed_token(&NewFeedToken {
                feed_id: Some(feed.id),
                token_hash: hash_token(&token),
                label: label.clone(),
                created_at: now,
            })
            .await?;
        let base = self.config.read().unwrap().base_url.trim_end_matches('/').to_string();
        let feed_url = format!("{base}/feeds/{}/rss.xml?token={token}", feed.uuid);
        Ok(FeedTokenView {
            id: token_id,
            label,
            token,
            feed_url,
        })
    }

    pub async fn revoke_feed_token(&self, id: i64) -> Result<bool, ServiceError> {
        Ok(self.store.revoke_feed_token(id, self.clock.now()).await?)
    }

    // -- jobs -----------------------------------------------------------------

    pub async fn list_jobs(&self, limit: u32) -> Result<Vec<JobView>, ServiceError> {
        let jobs = self.store.list_jobs(limit).await?;
        let mut views = Vec::with_capacity(jobs.len());
        for job in &jobs {
            let title = self
                .store
                .get_episode(job.episode_id)
                .await?
                .map(|episode| episode.title);
            views.push(job_view(job, title.as_deref()));
        }
        Ok(views)
    }

    pub async fn cancel_job(&self, id: &str) -> Result<JobView, ServiceError> {
        let job = self
            .store
            .get_job(id)
            .await?
            .ok_or_else(|| ServiceError::NotFound("job not found".to_string()))?;
        self.store.cancel_job(id, self.clock.now()).await?;
        let updated = self
            .store
            .get_job(id)
            .await?
            .ok_or_else(|| ServiceError::NotFound("job not found".to_string()))?;
        let title = self
            .store
            .get_episode(job.episode_id)
            .await?
            .map(|episode| episode.title);
        Ok(job_view(&updated, title.as_deref()))
    }

    // -- config ----------------------------------------------------------------

    pub async fn get_config(&self) -> Result<ConfigView, ServiceError> {
        let patch = self.store.get_setting("config").await?;
        let locked = config_locked_fields(&self.env, patch.as_deref());
        let config = self.config.read().unwrap().redacted_json();
        Ok(ConfigView { config, locked })
    }

    /// Merges a patch into the stored config, keeps existing endpoint secrets,
    /// validates, persists, and swaps the live config.
    pub async fn set_config(&self, patch: Value) -> Result<ConfigView, ServiceError> {
        if !patch.is_object() {
            return Err(ServiceError::BadRequest(
                "config patch must be an object".to_string(),
            ));
        }
        let existing_raw = self.store.get_setting("config").await?;
        let existing_value: Option<Value> = existing_raw
            .as_deref()
            .and_then(|raw| serde_json::from_str(raw).ok())
            .filter(Value::is_object);
        let mut merged: Value = existing_value.clone().unwrap_or_else(|| json!({}));
        merge_json(&mut merged, patch);
        if let Some(previous) = existing_value.as_ref() {
            preserve_endpoint_secrets(previous, &mut merged);
        }
        let merged_str = serde_json::to_string(&merged)
            .map_err(|e| ServiceError::BadRequest(e.to_string()))?;
        let (config, locked) = Config::load(Some(&merged_str), &self.env)
            .map_err(|e| ServiceError::BadRequest(e.to_string()))?;
        self.store.set_setting("config", &merged_str).await?;
        *self.config.write().unwrap() = config.clone();
        Ok(ConfigView {
            config: config.redacted_json(),
            locked,
        })
    }
}

// -- views ---------------------------------------------------------------------

fn fmt_ts(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[derive(Debug, Serialize)]
pub struct FeedSummary {
    pub id: i64,
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub image_url: Option<String>,
    pub rss_url: String,
    pub feed_url: String,
    pub episode_count: usize,
    pub ready_count: usize,
    pub last_changed_at: String,
}

#[derive(Debug, Serialize)]
pub struct EpisodeView {
    pub id: i64,
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub release_date: Option<String>,
    pub duration_secs: Option<f64>,
    pub image_url: Option<String>,
    pub season: Option<u32>,
    pub episode_number: Option<u32>,
    pub status: String,
    pub processing_failed: bool,
    pub ad_count: usize,
    pub ad_seconds: f64,
}

fn episode_view(episode: &EpisodeRecord) -> EpisodeView {
    let ads = episode.ad_ranges.clone().unwrap_or_default();
    let ad_seconds: f64 = ads.iter().map(|range| range.duration()).sum();
    EpisodeView {
        id: episode.id,
        uuid: episode.uuid.clone(),
        title: episode.title.clone(),
        description: episode.description.clone(),
        release_date: episode.release_date.map(fmt_ts),
        duration_secs: episode.processed_duration_secs.or(episode.duration_secs),
        image_url: episode.image_url.clone(),
        season: episode.season,
        episode_number: episode.episode_number,
        status: episode.status.as_str().to_string(),
        processing_failed: episode.processing_failed,
        ad_count: ads.len(),
        ad_seconds,
    }
}

#[derive(Debug, Serialize)]
pub struct JobView {
    pub id: String,
    pub episode_id: i64,
    pub episode_title: Option<String>,
    pub status: String,
    pub attempts: u32,
    pub max_attempts: u32,
    pub progress: f64,
    pub stage_progress: f64,
    pub step: Option<String>,
    pub skipped_stages: Vec<String>,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn job_view(job: &JobRecord, episode_title: Option<&str>) -> JobView {
    JobView {
        id: job.id.clone(),
        episode_id: job.episode_id,
        episode_title: episode_title.map(str::to_string),
        status: job.status.as_str().to_string(),
        attempts: job.attempts,
        max_attempts: job.max_attempts,
        progress: job.progress,
        stage_progress: job.stage_progress,
        step: job.step.clone(),
        skipped_stages: job.skipped_stages.clone(),
        error: job.error.clone(),
        created_at: fmt_ts(job.created_at),
        updated_at: fmt_ts(job.updated_at),
    }
}

#[derive(Debug, Serialize)]
pub struct FeedTokenView {
    pub id: i64,
    pub label: Option<String>,
    pub token: String,
    pub feed_url: String,
}

#[derive(Debug, Serialize)]
pub struct ConfigView {
    pub config: Value,
    pub locked: Vec<String>,
}

// -- sync helpers ---------------------------------------------------------------

fn validate_url(raw: &str) -> Result<Url, ServiceError> {
    let url = Url::parse(raw.trim()).map_err(|e| ServiceError::BadRequest(e.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(ServiceError::BadRequest(
            "URL must use http or https".to_string(),
        ));
    }
    Ok(url)
}

fn policy_for(feed: &FeedRecord, config: &ProcessingConfig) -> SyncPolicy {
    SyncPolicy {
        auto_clean_new: feed
            .auto_clean_new_episodes
            .unwrap_or(config.auto_clean_new_episodes),
        title_excludes: feed.title_exclude.clone().unwrap_or_default(),
    }
}

fn config_locked_fields(env: &BTreeMap<String, String>, patch: Option<&str>) -> Vec<String> {
    match Config::load(patch, env) {
        Ok((_, locked)) => locked,
        Err(_) => Vec::new(),
    }
}

fn merge_json(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            for (key, value) in patch_map {
                match base_map.get_mut(&key) {
                    Some(existing) => merge_json(existing, value),
                    None => {
                        base_map.insert(key, value);
                    }
                }
            }
        }
        (base, patch) => *base = patch,
    }
}

fn preserve_endpoint_secrets(previous: &Value, merged: &mut Value) {
    let Some(incoming) = merged.get_mut("endpoints").and_then(Value::as_array_mut) else {
        return;
    };
    let previous_endpoints = previous.get("endpoints").and_then(Value::as_array);
    for endpoint in incoming {
        let Some(object) = endpoint.as_object_mut() else {
            continue;
        };
        let Some(id) = object.get("id").and_then(Value::as_str) else {
            continue;
        };
        let needs_key = matches!(object.get("api_key"), None | Some(Value::Null));
        if !needs_key {
            continue;
        }
        let Some(existing_key) = previous_endpoints
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
            })
            .and_then(|item| item.get("api_key"))
            .cloned()
        else {
            continue;
        };
        object.insert("api_key".to_string(), existing_key);
    }
}

// -- bootstrap ---------------------------------------------------------------------

/// Opens the store in `data_dir`, loads config from store and env, and builds
/// a ready-to-use service. Used by the CLI and the MCP server.
pub async fn connect(
    data_dir: &Path,
    env: &BTreeMap<String, String>,
) -> Result<(Store, Arc<RwLock<Config>>, Service), Box<dyn std::error::Error>> {
    tokio::fs::create_dir_all(data_dir).await?;
    let store = Store::connect(&data_dir.join("bloopfeed.db")).await?;
    let stored_patch = store.get_setting("config").await?;
    let (config, _locked) = Config::load(stored_patch.as_deref(), env)?;
    let config = Arc::new(RwLock::new(config));
    let fetch_timeout = config.read().unwrap().llm.timeout_secs.clamp(10, 120);
    let feed_fetcher = Arc::new(RuntimeFeedFetcher::new(fetch_timeout)?);
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let catalog = Arc::new(ItunesCatalog::new(10)?);
    let service = Service::new(
        store.clone(),
        config.clone(),
        env.clone(),
        feed_fetcher,
        clock,
    )
    .with_catalog(catalog);
    Ok((store, config, service))
}

// -- registry ------------------------------------------------------------------------

/// One definition per service method. The CLI and MCP server are generated
/// from this list, so a new method appears in both clients with no extra code.
pub struct MethodDef {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON Schema for the arguments object.
    pub input_schema: Value,
    pub handler: fn(&Service, Value) -> BoxFuture<'static, Result<Value, ServiceError>>,
}

pub fn method_registry() -> &'static [MethodDef] {
    static REGISTRY: OnceLock<Vec<MethodDef>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        vec![
            MethodDef {
                name: "list_feeds",
                description: "List all podcasts with episode counts.",
                input_schema: object_schema(&[]),
                handler: |svc, _args| {
                    let svc = svc.clone();
                    async move { Ok(json!({"feeds": svc.list_feeds().await?})) }.boxed()
                },
            },
            MethodDef {
                name: "search_podcasts",
                description: "Search the podcast catalog by name. Returns each show id, title, author, and RSS feed URL; pass the feed URL to add_feed.",
                input_schema: object_schema(&[("query", "string", "Podcast name or topic", true)]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: SearchPodcastsRequest = req(args)?;
                        Ok(json!({
                            "query": req.query,
                            "results": svc.search_podcasts(&req.query).await?,
                        }))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "add_feed",
                description: "Add a podcast by RSS URL and sync its episodes.",
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "rss_url": {"type": "string", "description": "RSS feed URL"},
                        "backfill": {
                            "type": ["integer", "string"],
                            "description": "Past episodes to clean now: a count, or \"all\". Default: none (new episodes only)."
                        }
                    },
                    "required": ["rss_url"],
                    "additionalProperties": false,
                }),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: AddFeedRequest = req(args)?;
                        let (feed, created) = svc.add_feed(&req.rss_url, req.backfill).await?;
                        let summary = svc.feed_summary(&feed).await?;
                        Ok(json!({"feed": summary, "created": created}))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "delete_feed",
                description: "Delete a podcast and its episodes.",
                input_schema: object_schema(&[("id", "integer", "Feed ID", true)]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: IdRequest = req(args)?;
                        Ok(json!({"deleted": svc.delete_feed(req.id).await?}))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "refresh_feed",
                description: "Re-fetch a podcast feed and sync new episodes.",
                input_schema: object_schema(&[("id", "integer", "Feed ID", true)]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: IdRequest = req(args)?;
                        let feed = svc.refresh_feed(req.id).await?;
                        let summary = svc.feed_summary(&feed).await?;
                        Ok(json!({"feed": summary}))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "list_episodes",
                description: "List episodes of a podcast.",
                input_schema: object_schema(&[("feed_id", "integer", "Feed ID", true)]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: FeedIdRequest = req(args)?;
                        Ok(json!({"episodes": svc.list_episodes(req.feed_id).await?}))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "create_feed_token",
                description: "Create an access token for a podcast RSS URL.",
                input_schema: object_schema(&[
                    ("feed_id", "integer", "Feed ID", true),
                    ("label", "string", "Optional label", false),
                ]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: CreateFeedTokenRequest = req(args)?;
                        Ok(json!(svc.create_feed_token(req.feed_id, req.label).await?))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "revoke_feed_token",
                description: "Revoke a feed access token.",
                input_schema: object_schema(&[("id", "integer", "Token ID", true)]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: IdRequest = req(args)?;
                        Ok(json!({"revoked": svc.revoke_feed_token(req.id).await?}))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "process_episode",
                description: "Enqueue a processing job for an episode.",
                input_schema: object_schema(&[("episode_id", "integer", "Episode ID", true)]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: EpisodeIdRequest = req(args)?;
                        Ok(json!({"job": svc.process_episode(req.episode_id).await?}))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "list_jobs",
                description: "List recent processing jobs.",
                input_schema: object_schema(&[("limit", "integer", "Maximum jobs to return", false)]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: ListJobsRequest = req(args)?;
                        let limit = req.limit.unwrap_or(DEFAULT_JOB_LIMIT);
                        Ok(json!({"jobs": svc.list_jobs(limit).await?}))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "cancel_job",
                description: "Cancel a queued or running job.",
                input_schema: object_schema(&[("id", "string", "Job ID", true)]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: JobIdRequest = req(args)?;
                        Ok(json!({"job": svc.cancel_job(&req.id).await?}))
                    }
                    .boxed()
                },
            },
            MethodDef {
                name: "get_config",
                description: "Read the current configuration (secrets redacted).",
                input_schema: object_schema(&[]),
                handler: |svc, _args| {
                    let svc = svc.clone();
                    async move { Ok(json!(svc.get_config().await?)) }.boxed()
                },
            },
            MethodDef {
                name: "set_config",
                description: "Merge a configuration patch and persist it.",
                input_schema: object_schema(&[("patch", "object", "Config patch object", true)]),
                handler: |svc, args| {
                    let svc = svc.clone();
                    async move {
                        let req: SetConfigRequest = req(args)?;
                        Ok(json!(svc.set_config(req.patch).await?))
                    }
                    .boxed()
                },
            },
        ]
    })
}

fn object_schema(properties: &[(&'static str, &'static str, &'static str, bool)]) -> Value {
    let mut props = serde_json::Map::new();
    let mut required = Vec::new();
    for (name, kind, description, is_required) in properties {
        props.insert(
            (*name).to_string(),
            json!({"type": kind, "description": description}),
        );
        if *is_required {
            required.push((*name).to_string());
        }
    }
    json!({
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": false,
    })
}

pub fn find_method(name: &str) -> Option<&'static MethodDef> {
    method_registry().iter().find(|method| method.name == name)
}

/// Whether a registry method only reads state. The MCP server publishes this
/// as `readOnlyHint`, so an untrusted harness runs read tools without
/// approval and asks before a write.
pub fn is_read_only(name: &str) -> bool {
    matches!(
        name,
        "list_feeds" | "search_podcasts" | "list_episodes" | "list_jobs" | "get_config"
    )
}

/// Dispatches one registry method. Used by the CLI and the MCP server.
pub async fn call_method(
    service: &Service,
    name: &str,
    args: Value,
) -> Result<Value, ServiceError> {
    let method = find_method(name)
        .ok_or_else(|| ServiceError::BadRequest(format!("unknown method: {name}")))?;
    (method.handler)(service, args).await
}

fn req<T: DeserializeOwned>(args: Value) -> Result<T, ServiceError> {
    serde_json::from_value(args).map_err(|e| ServiceError::BadRequest(e.to_string()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchPodcastsRequest {
    query: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddFeedRequest {
    rss_url: String,
    #[serde(default)]
    backfill: Backfill,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdRequest {
    id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FeedIdRequest {
    feed_id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateFeedTokenRequest {
    feed_id: i64,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EpisodeIdRequest {
    episode_id: i64,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ListJobsRequest {
    #[serde(default)]
    limit: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JobIdRequest {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetConfigRequest {
    patch: Value,
}