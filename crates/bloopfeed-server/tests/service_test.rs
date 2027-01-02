use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, TimeZone, Utc};
use bloopfeed_core::config::Config;
use bloopfeed_core::feed::{Backfill, EpisodeInput};
use bloopfeed_core::rss::ParsedFeed;
use bloopfeed_server::catalog::PodcastCatalog;
use bloopfeed_server::service::{self, Service, ServiceError};
use bloopfeed_server::{Clock, FeedFetcher, FetchedFeed};
use bloopfeed_store::{CatalogPodcast, Store};

#[derive(Clone, Default)]
struct TestClock {
    now: Arc<Mutex<DateTime<Utc>>>,
}

impl TestClock {
    fn new() -> Self {
        Self {
            now: Arc::new(Mutex::new(Utc.timestamp_opt(1_700_000_000, 0).unwrap())),
        }
    }
}

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap()
    }
}

#[derive(Default)]
struct FakeFetcher {
    responses: Mutex<VecDeque<Result<FetchedFeed, String>>>,
}

impl FakeFetcher {
    fn push_ok(&self, feed: ParsedFeed) {
        self.responses.lock().unwrap().push_back(Ok(FetchedFeed {
            not_modified: false,
            feed: Some(feed),
            etag: Some("etag-1".to_string()),
            last_modified: None,
        }));
    }
}

#[async_trait]
impl FeedFetcher for FakeFetcher {
    async fn fetch(
        &self,
        _url: &str,
        _etag: Option<&str>,
        _last_modified: Option<&str>,
    ) -> Result<FetchedFeed, String> {
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err("no fake response queued".to_string()))
    }
}

fn ep(guid: &str, title: &str, day: u32) -> EpisodeInput {
    EpisodeInput {
        guid: guid.to_string(),
        download_url: format!("https://cdn/{guid}.mp3"),
        title: title.to_string(),
        description: None,
        release_date: Some(Utc.with_ymd_and_hms(2024, 1, day, 12, 0, 0).unwrap()),
        duration_secs: Some(120.0),
        image_url: None,
        season: None,
        episode_number: None,
    }
}

fn parsed_feed(title: &str, episodes: Vec<EpisodeInput>) -> ParsedFeed {
    ParsedFeed {
        title: title.to_string(),
        description: None,
        author: None,
        image_url: None,
        language: None,
        episodes,
    }
}

async fn harness() -> (Service, Arc<FakeFetcher>) {
    let store = Store::connect_in_memory().await.unwrap();
    let fetcher = Arc::new(FakeFetcher::default());
    let service = Service::new(
        store,
        Arc::new(RwLock::new(Config::default())),
        BTreeMap::new(),
        fetcher.clone(),
        Arc::new(TestClock::new()),
    );
    (service, fetcher)
}

#[tokio::test]
async fn add_feed_syncs_episodes_and_creates_summary() {
    let (svc, fetcher) = harness().await;
    fetcher.push_ok(parsed_feed("Test Show", vec![ep("g1", "One", 1)]));

    let (feed, created) = svc.add_feed("https://up/rss", Backfill::None).await.unwrap();
    assert!(created);
    assert_eq!(feed.title, "Test Show");

    let listing = svc.list_feeds().await.unwrap();
    assert_eq!(listing.len(), 1);
    assert_eq!(listing[0].title, "Test Show");
    assert_eq!(listing[0].episode_count, 1);
    assert!(listing[0].feed_url.starts_with("http://localhost:8080/feeds/"));
}

#[tokio::test]
async fn add_feed_rejects_bad_url_and_duplicate_refreshes() {
    let (svc, fetcher) = harness().await;
    let err = svc.add_feed("not a url", Backfill::None).await.unwrap_err();
    assert!(matches!(err, ServiceError::BadRequest(_)));

    fetcher.push_ok(parsed_feed("Show", vec![ep("g1", "One", 1)]));
    let (_, created) = svc.add_feed("https://up/rss", Backfill::None).await.unwrap();
    assert!(created);

    // Same URL again: refreshes instead of creating a second feed.
    fetcher.push_ok(parsed_feed("Show", vec![ep("g1", "One", 1), ep("g2", "Two", 2)]));
    let (feed, created) = svc.add_feed(" https://up/rss ", Backfill::None).await.unwrap();
    assert!(!created);
    assert_eq!(feed.id, 1);
    assert_eq!(svc.list_episodes(1).await.unwrap().len(), 2);
}

#[tokio::test]
async fn delete_feed_reports_existence() {
    let (svc, fetcher) = harness().await;
    fetcher.push_ok(parsed_feed("Show", vec![]));
    svc.add_feed("https://up/rss", Backfill::None).await.unwrap();
    assert!(svc.delete_feed(1).await.unwrap());
    assert!(!svc.delete_feed(1).await.unwrap());
    assert!(!svc.delete_feed(99).await.unwrap());
}

#[tokio::test]
async fn refresh_feed_picks_up_new_episodes() {
    let (svc, fetcher) = harness().await;
    fetcher.push_ok(parsed_feed("Show", vec![ep("g1", "One", 1)]));
    svc.add_feed("https://up/rss", Backfill::None).await.unwrap();

    fetcher.push_ok(parsed_feed("Show", vec![ep("g1", "One", 1), ep("g2", "Two", 2)]));
    let feed = svc.refresh_feed(1).await.unwrap();
    assert_eq!(feed.id, 1);
    assert_eq!(svc.list_episodes(1).await.unwrap().len(), 2);

    let err = svc.refresh_feed(42).await.unwrap_err();
    assert!(matches!(err, ServiceError::NotFound(_)));
}

#[tokio::test]
async fn refresh_backfills_season_and_episode_number() {
    let (svc, fetcher) = harness().await;
    fetcher.push_ok(parsed_feed("Show", vec![ep("g1", "One", 1)]));
    svc.add_feed("https://up/rss", Backfill::None).await.unwrap();

    let mut numbered = ep("g1", "One", 1);
    numbered.season = Some(2);
    numbered.episode_number = Some(4);
    fetcher.push_ok(parsed_feed("Show", vec![numbered]));
    svc.refresh_feed(1).await.unwrap();

    let episode = &svc.list_episodes(1).await.unwrap()[0];
    assert_eq!(episode.season, Some(2));
    assert_eq!(episode.episode_number, Some(4));
}

#[tokio::test]
async fn feed_token_lifecycle() {
    let (svc, fetcher) = harness().await;
    fetcher.push_ok(parsed_feed("Show", vec![]));
    svc.add_feed("https://up/rss", Backfill::None).await.unwrap();

    let token = svc
        .create_feed_token(1, Some("lab".to_string()))
        .await
        .unwrap();
    assert!(!token.token.is_empty());
    assert_eq!(token.label.as_deref(), Some("lab"));
    assert!(token.feed_url.contains(&token.token));

    assert!(svc.revoke_feed_token(token.id).await.unwrap());
    assert!(!svc.revoke_feed_token(token.id).await.unwrap());
}

#[tokio::test]
async fn add_feed_cleans_backfill_selection_newest_first() {
    let (svc, fetcher) = harness().await;
    fetcher.push_ok(parsed_feed(
        "Show",
        vec![ep("g1", "One", 1), ep("g3", "Three", 3), ep("g2", "Two", 2)],
    ));
    svc.add_feed("https://up/rss", Backfill::Latest(2))
        .await
        .unwrap();

    let jobs = svc.list_jobs(10).await.unwrap();
    let mut titles = Vec::new();
    for job in jobs {
        let episode = svc
            .store
            .get_episode(job.episode_id)
            .await
            .unwrap()
            .unwrap();
        titles.push(episode.title);
    }
    assert_eq!(titles.len(), 2);
    assert!(titles.contains(&"Three".to_string()));
    assert!(titles.contains(&"Two".to_string()));

    let episodes = svc.list_episodes(1).await.unwrap();
    let one = episodes.iter().find(|episode| episode.title == "One").unwrap();
    assert_eq!(one.status, "idle");
}

#[tokio::test]
async fn refresh_auto_cleans_new_episodes_only() {
    let (svc, fetcher) = harness().await;
    fetcher.push_ok(parsed_feed("Show", vec![ep("g1", "One", 5)]));
    svc.add_feed("https://up/rss", Backfill::None).await.unwrap();
    assert!(svc.list_jobs(10).await.unwrap().is_empty());

    fetcher.push_ok(parsed_feed(
        "Show",
        vec![
            ep("g1", "One", 5),
            ep("g2", "New", 6),
            ep("g0", "Back catalog", 4),
        ],
    ));
    svc.refresh_feed(1).await.unwrap();

    let jobs = svc.list_jobs(10).await.unwrap();
    assert_eq!(jobs.len(), 1);
    let target = svc
        .store
        .get_episode(jobs[0].episode_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(target.title, "New");
}

#[tokio::test]
async fn process_episode_enqueues_job_and_cancel_works() {
    let (svc, fetcher) = harness().await;
    fetcher.push_ok(parsed_feed("Show", vec![ep("g1", "One", 1)]));
    svc.add_feed("https://up/rss", Backfill::None).await.unwrap();

    let job = svc.process_episode(1).await.unwrap();
    assert_eq!(job.episode_id, 1);
    assert_eq!(job.episode_title.as_deref(), Some("One"));
    assert_eq!(job.status.as_str(), "queued");

    let cancelled = svc.cancel_job(&job.id).await.unwrap();
    assert_eq!(cancelled.status.as_str(), "cancelled");

    let err = svc.cancel_job("missing").await.unwrap_err();
    assert!(matches!(err, ServiceError::NotFound(_)));
}

#[tokio::test]
async fn process_episode_missing_fails() {
    let (svc, _fetcher) = harness().await;
    let err = svc.process_episode(99).await.unwrap_err();
    assert!(matches!(err, ServiceError::NotFound(_)));
}

#[tokio::test]
async fn config_round_trip() {
    let (svc, _fetcher) = harness().await;
    let before = svc.get_config().await.unwrap();
    assert!(before.locked.is_empty());

    let after = svc
        .set_config(serde_json::json!({"llm": {"model": "test-model"}}))
        .await
        .unwrap();
    assert_eq!(after.config["llm"]["model"], "test-model");

    let reread = svc.get_config().await.unwrap();
    assert_eq!(reread.config["llm"]["model"], "test-model");

    let err = svc.set_config(serde_json::json!("nope")).await.unwrap_err();
    assert!(matches!(err, ServiceError::BadRequest(_)));
}

#[tokio::test]
async fn registry_covers_every_method_and_dispatches() {
    let (svc, fetcher) = harness().await;
    let registry = service::method_registry();
    assert!(!registry.is_empty());

    let names: Vec<&str> = registry.iter().map(|m| m.name).collect();
    for name in [
        "list_feeds",
        "add_feed",
        "delete_feed",
        "refresh_feed",
        "list_episodes",
        "create_feed_token",
        "revoke_feed_token",
        "process_episode",
        "list_jobs",
        "cancel_job",
        "get_config",
        "set_config",
    ] {
        assert!(names.contains(&name), "missing method: {name}");
    }

    for method in registry {
        assert_eq!(method.input_schema["type"], "object", "{}", method.name);
        assert!(!method.description.is_empty(), "{}", method.name);
    }

    fetcher.push_ok(parsed_feed("Show", vec![ep("g1", "One", 1)]));
    let added = service::call_method(&svc, "add_feed", serde_json::json!({"rss_url": "https://up/rss", "backfill": "all"}))
        .await
        .unwrap();
    assert_eq!(added["created"], true);
    assert_eq!(added["feed"]["title"], "Show");
    assert_eq!(svc.list_jobs(10).await.unwrap().len(), 1);

    let listed = service::call_method(&svc, "list_feeds", serde_json::json!({}))
        .await
        .unwrap();
    assert_eq!(listed["feeds"].as_array().unwrap().len(), 1);

    // Missing required argument is a bad request, not a panic.
    let err = service::call_method(&svc, "add_feed", serde_json::json!({}))
        .await
        .unwrap_err();
    assert!(matches!(err, ServiceError::BadRequest(_)));

    // Unknown method is reported, not silently ignored.
    let err = service::call_method(&svc, "no_such_method", serde_json::json!({}))
        .await
        .unwrap_err();
    assert!(matches!(err, ServiceError::BadRequest(_)));
}

#[tokio::test]
async fn connect_builds_a_service_from_a_data_dir() {
    let dir = tempfile::tempdir().unwrap();
    let (store, config, svc) = service::connect(dir.path(), &BTreeMap::new()).await.unwrap();
    assert!(svc.list_feeds().await.unwrap().is_empty());
    // Config persists across reconnects.
    svc.set_config(serde_json::json!({"llm": {"model": "persisted"}}))
        .await
        .unwrap();
    drop(store);
    drop(config);
    let (_store, config2, _svc) = service::connect(dir.path(), &BTreeMap::new()).await.unwrap();
    assert_eq!(config2.read().unwrap().llm.model, "persisted");
}
struct FixedCatalog;

#[async_trait]
impl PodcastCatalog for FixedCatalog {
    async fn search(&self, query: &str) -> Result<Vec<CatalogPodcast>, String> {
        if query != "tech" {
            return Ok(Vec::new());
        }
        Ok(vec![CatalogPodcast {
            id: "42".to_string(),
            title: "Tech Show".to_string(),
            author: "Someone".to_string(),
            category: None,
            episode_count: Some(10),
            image_url: None,
            feed_url: "https://feeds/tech.xml".to_string(),
            release_date: None,
        }])
    }
}

#[tokio::test]
async fn search_podcasts_tool_returns_catalog_results() {
    let (svc, _) = harness().await;
    let svc = svc.with_catalog(Arc::new(FixedCatalog));

    let result = service::call_method(
        &svc,
        "search_podcasts",
        serde_json::json!({"query": "tech"}),
    )
    .await
    .unwrap();
    assert_eq!(result["query"], "tech");
    assert_eq!(result["results"][0]["id"], "42");
    assert_eq!(result["results"][0]["feed_url"], "https://feeds/tech.xml");

    let missing = service::call_method(&svc, "search_podcasts", serde_json::json!({})).await;
    assert!(matches!(missing, Err(ServiceError::BadRequest(_))));
}
