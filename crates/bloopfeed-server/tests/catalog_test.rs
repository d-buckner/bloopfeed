use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use bloopfeed_server::catalog::{parse_search_json, CachedCatalog, CatalogPodcast, PodcastCatalog};
use bloopfeed_server::Clock;
use bloopfeed_store::Store;
use chrono::{DateTime, Duration, TimeZone, Utc};

struct TestClock {
    now: Arc<Mutex<DateTime<Utc>>>,
}

impl TestClock {
    fn new() -> Self {
        Self {
            now: Arc::new(Mutex::new(Utc.timestamp_opt(1_700_000_000, 0).unwrap())),
        }
    }

    fn advance(&self, seconds: i64) {
        let mut now = self.now.lock().unwrap();
        *now += Duration::seconds(seconds);
    }
}

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap()
    }
}

struct FakeCatalog {
    calls: Mutex<Vec<String>>,
    fail: Mutex<bool>,
}

impl FakeCatalog {
    fn new() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            fail: Mutex::new(false),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl PodcastCatalog for FakeCatalog {
    async fn search(&self, query: &str) -> Result<Vec<CatalogPodcast>, String> {
        self.calls.lock().unwrap().push(query.to_string());
        if *self.fail.lock().unwrap() {
            return Err("catalog unavailable".to_string());
        }
        Ok(vec![CatalogPodcast {
            id: "1".to_string(),
            title: format!("Show for {query}"),
            author: "Author".to_string(),
            category: Some("Technology".to_string()),
            episode_count: Some(12),
            image_url: Some("https://img/art.jpg".to_string()),
            feed_url: "https://example.com/feed.xml".to_string(),
            release_date: Some("2026-12-01T00:00:00Z".to_string()),
        }])
    }
}

#[tokio::test]
async fn cached_catalog_reuses_results_until_the_ttl_expires() {
    let clock = Arc::new(TestClock::new());
    let inner = Arc::new(FakeCatalog::new());
    let store = Store::connect_in_memory().await.unwrap();
    let catalog = CachedCatalog::new(inner.clone(), store, clock.clone(), Duration::hours(1));

    let first = catalog.search("Hard Fork").await.unwrap();
    let second = catalog.search("  hard fork ").await.unwrap();
    assert_eq!(first, second);
    assert_eq!(inner.calls(), vec!["hard fork"]);

    clock.advance(3601);
    catalog.search("hard fork").await.unwrap();
    assert_eq!(inner.calls(), vec!["hard fork", "hard fork"]);
}

#[tokio::test]
async fn cached_catalog_caches_trending_separately_and_does_not_cache_errors() {
    let clock = Arc::new(TestClock::new());
    let inner = Arc::new(FakeCatalog::new());
    let store = Store::connect_in_memory().await.unwrap();
    let catalog = CachedCatalog::new(inner.clone(), store, clock.clone(), Duration::hours(1));

    catalog.search("").await.unwrap();
    catalog.search("   ").await.unwrap();
    assert_eq!(inner.calls(), vec![""]);

    *inner.fail.lock().unwrap() = true;
    let err = catalog.search("news").await.unwrap_err();
    assert_eq!(err, "catalog unavailable");
    *inner.fail.lock().unwrap() = false;
    catalog.search("news").await.unwrap();
    assert_eq!(inner.calls(), vec!["", "news", "news"]);
}

#[test]
fn parse_search_json_reads_release_date_and_episode_count() {
    let body = r#"{"results":[{
        "collectionId": 42,
        "collectionName": "Test Show",
        "artistName": "Test Studio",
        "primaryGenreName": "Technology",
        "trackCount": 120,
        "artworkUrl600": "https://img/art.jpg",
        "feedUrl": "https://example.com/feed.xml",
        "contentAdvisoryRating": "Explicit",
        "releaseDate": "2026-12-20T12:00:00Z"
    }]}"#;
    let parsed = parse_search_json(body).unwrap();
    assert_eq!(parsed.len(), 1);
    let show = &parsed[0];
    assert_eq!(show.release_date.as_deref(), Some("2026-12-20T12:00:00Z"));
    assert_eq!(show.episode_count, Some(120));
}
