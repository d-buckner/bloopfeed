use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use chrono::{DateTime, TimeZone, Utc};
use bloopfeed_core::auth::{hash_password, hash_token};
use bloopfeed_core::config::Config;
use bloopfeed_core::feed::EpisodeInput;
use bloopfeed_core::rss::ParsedFeed;
use bloopfeed_core::transcript::Transcript;
use bloopfeed_server::catalog::{CachedCatalog, CatalogPodcast, PodcastCatalog};
use bloopfeed_server::models::ModelLister;
use bloopfeed_server::{
    build_router, AppState, Clock, FeedFetcher, FetchedFeed,
};
use bloopfeed_store::Store;
use tower::ServiceExt;

#[derive(Clone)]
struct TestClock {
    now: Arc<Mutex<DateTime<Utc>>>,
}

impl TestClock {
    fn new() -> Self {
        Self {
            now: Arc::new(Mutex::new(ts(0))),
        }
    }

    fn set(&self, value: DateTime<Utc>) {
        *self.now.lock().unwrap() = value;
    }
}

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap()
    }
}

type FetchCall = (String, Option<String>, Option<String>);

#[derive(Default)]
struct FakeFetcher {
    responses: Mutex<VecDeque<Result<FetchedFeed, String>>>,
    calls: Mutex<Vec<FetchCall>>,
}

impl FakeFetcher {
    fn push(&self, response: Result<FetchedFeed, String>) {
        self.responses.lock().unwrap().push_back(response);
    }

    fn push_ok(&self, feed: ParsedFeed, etag: Option<&str>, last_modified: Option<&str>) {
        self.push(Ok(FetchedFeed {
            not_modified: false,
            feed: Some(feed),
            etag: etag.map(str::to_string),
            last_modified: last_modified.map(str::to_string),
        }));
    }

    fn push_not_modified(&self) {
        self.push(Ok(FetchedFeed {
            not_modified: true,
            feed: None,
            etag: None,
            last_modified: None,
        }));
    }

    fn push_err(&self, message: &str) {
        self.push(Err(message.to_string()));
    }
}

#[async_trait]
impl FeedFetcher for FakeFetcher {
    async fn fetch(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<FetchedFeed, String> {
        self.calls.lock().unwrap().push((
            url.to_string(),
            etag.map(str::to_string),
            last_modified.map(str::to_string),
        ));
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| Err("no fake response queued".to_string()))
    }
}

#[derive(Default)]
struct FakeCatalog {
    calls: Mutex<Vec<String>>,
}

impl FakeCatalog {
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl PodcastCatalog for FakeCatalog {
    async fn search(&self, query: &str) -> Result<Vec<CatalogPodcast>, String> {
        self.calls.lock().unwrap().push(query.to_string());
        Ok(vec![CatalogPodcast {
            id: "1528594034".to_string(),
            title: format!("Search: {query}"),
            author: "The New York Times".to_string(),
            category: Some("Technology".to_string()),
            episode_count: Some(48),
            image_url: Some("https://img/art.jpg".to_string()),
            feed_url: "https://feeds.simplecast.com/6HKOhNgS".to_string(),
            release_date: Some("2026-12-01T00:00:00Z".to_string()),
        }])
    }
}

#[derive(Default)]
struct FakeModelLister {
    calls: Mutex<Vec<(String, Option<String>)>>,
    fail: Mutex<bool>,
}

impl FakeModelLister {
    fn calls(&self) -> Vec<(String, Option<String>)> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl ModelLister for FakeModelLister {
    async fn list_models(
        &self,
        base_url: &str,
        api_key: Option<&str>,
    ) -> Result<Vec<String>, String> {
        self.calls
            .lock()
            .unwrap()
            .push((base_url.to_string(), api_key.map(str::to_string)));
        if *self.fail.lock().unwrap() {
            return Err("upstream model list failed".to_string());
        }
        Ok(vec!["model-a".to_string(), "model-b".to_string()])
    }
}

fn ts(secs: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(1_700_000_000 + secs, 0).unwrap()
}

fn parsed_feed(title: &str, episodes: Vec<EpisodeInput>) -> ParsedFeed {
    ParsedFeed {
        title: title.to_string(),
        description: Some("desc".to_string()),
        author: Some("author".to_string()),
        image_url: Some("https://img/logo.png".to_string()),
        language: Some("en".to_string()),
        episodes,
    }
}

fn ep(guid: &str, title: &str, day: u32) -> EpisodeInput {
    EpisodeInput {
        guid: guid.to_string(),
        download_url: format!("https://cdn/{guid}.mp3"),
        title: title.to_string(),
        description: Some(format!("description {guid}")),
        release_date: Some(Utc.with_ymd_and_hms(2024, 1, day, 12, 0, 0).unwrap()),
        duration_secs: Some(120.0),
        image_url: Some("https://img/ep.png".to_string()),
        season: None,
        episode_number: None,
    }
}

struct Harness {
    app: axum::Router,
    state: AppState,
    fetcher: Arc<FakeFetcher>,
    catalog: Arc<FakeCatalog>,
    model_lister: Arc<FakeModelLister>,
    clock: TestClock,
}

async fn harness_with(config: Config, env: BTreeMap<String, String>) -> Harness {
    build_harness(config, env, None).await
}

async fn harness_with_web_dir(dir: std::path::PathBuf) -> Harness {
    build_harness(Config::default(), BTreeMap::new(), Some(dir)).await
}

async fn build_harness(
    config: Config,
    env: BTreeMap<String, String>,
    web_dir: Option<std::path::PathBuf>,
) -> Harness {
    let store = Store::connect_in_memory().await.unwrap();
    let cache_store = store.clone();
    let fetcher = Arc::new(FakeFetcher::default());
    let catalog = Arc::new(FakeCatalog::default());
    let model_lister = Arc::new(FakeModelLister::default());
    let clock = TestClock::new();
    let clock_arc: Arc<dyn Clock> = Arc::new(clock.clone());
    let state = AppState {
        store,
        config: Arc::new(RwLock::new(config)),
        env,
        feed_fetcher: fetcher.clone(),
        catalog: Arc::new(CachedCatalog::new(
            catalog.clone(),
            cache_store,
            clock_arc.clone(),
            chrono::Duration::hours(1),
        )),
        model_lister: model_lister.clone(),
        web_dir,
        clock: clock_arc,
    };
    let app = build_router(state.clone());
    Harness {
        app,
        state,
        fetcher,
        catalog,
        model_lister,
        clock,
    }
}

async fn harness() -> Harness {
    harness_with(Config::default(), BTreeMap::new()).await
}

fn json_request(method: &str, uri: &str, body: serde_json::Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap()
}

async fn send(app: &axum::Router, req: Request<Body>) -> axum::response::Response {
    app.clone().oneshot(req).await.unwrap()
}

async fn json_body(resp: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn add_feed(h: &Harness, feed: ParsedFeed) -> serde_json::Value {
    add_feed_with(h, feed, serde_json::json!({"rss_url": "https://up/rss"})).await
}

async fn add_feed_with(h: &Harness, feed: ParsedFeed, body: serde_json::Value) -> serde_json::Value {
    h.fetcher.push_ok(feed, Some("etag-1"), Some("LM-1"));
    let resp = send(&h.app, json_request("POST", "/api/feeds", body)).await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    json_body(resp).await
}

#[tokio::test]
async fn health_and_me_work_without_auth() {
    let h = harness().await;
    let resp = send(
        &h.app,
        Request::builder().uri("/api/health").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(json_body(resp).await, serde_json::json!({"status": "ok"}));

    let resp = send(
        &h.app,
        Request::builder().uri("/api/me").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["authenticated"], true);
}

#[tokio::test]
async fn add_feed_syncs_episodes_without_cleaning_past_ones_by_default() {
    let h = harness().await;
    let feed = add_feed(
        &h,
        parsed_feed(
            "Test Show",
            vec![ep("g1", "Old", 1), ep("g2", "New", 2)],
        ),
    )
    .await;
    assert_eq!(feed["title"], "Test Show");
    assert_eq!(feed["episode_count"], 2);
    assert_eq!(feed["ready_count"], 0);
    let feed_id = feed["id"].as_i64().unwrap();
    assert_eq!(feed["feed_url"], format!("http://localhost:8080/feeds/{}/rss.xml", feed["uuid"].as_str().unwrap()));

    let episodes = {
        let resp = send(
            &h.app,
            Request::builder()
                .uri(format!("/api/feeds/{feed_id}/episodes"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::OK);
        json_body(resp).await
    };
    let list = episodes["episodes"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["title"], "New");
    assert_eq!(list[0]["status"], "idle");
    assert_eq!(list[1]["title"], "Old");
    assert_eq!(list[1]["status"], "idle");

    let jobs = {
        let resp = send(
            &h.app,
            Request::builder().uri("/api/jobs").body(Body::empty()).unwrap(),
        )
        .await;
        json_body(resp).await
    };
    let jobs = jobs["jobs"].as_array().unwrap();
    assert!(jobs.is_empty());

    let feeds = {
        let resp = send(
            &h.app,
            Request::builder().uri("/api/feeds").body(Body::empty()).unwrap(),
        )
        .await;
        json_body(resp).await
    };
    assert_eq!(feeds["feeds"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn add_feed_backfill_enqueues_selected_past_episodes() {
    let h = harness().await;
    let feed = add_feed_with(
        &h,
        parsed_feed(
            "Test Show",
            vec![ep("g1", "Old", 1), ep("g2", "Middle", 2), ep("g3", "New", 3)],
        ),
        serde_json::json!({"rss_url": "https://up/rss", "backfill": 2}),
    )
    .await;
    let feed_id = feed["id"].as_i64().unwrap();
    let episodes = {
        let resp = send(
            &h.app,
            Request::builder()
                .uri(format!("/api/feeds/{feed_id}/episodes"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        json_body(resp).await
    };
    let list = episodes["episodes"].as_array().unwrap();
    assert_eq!(list[0]["title"], "New");
    assert_eq!(list[0]["status"], "queued");
    assert_eq!(list[1]["title"], "Middle");
    assert_eq!(list[1]["status"], "queued");
    assert_eq!(list[2]["title"], "Old");
    assert_eq!(list[2]["status"], "idle");

    let jobs = {
        let resp = send(
            &h.app,
            Request::builder().uri("/api/jobs").body(Body::empty()).unwrap(),
        )
        .await;
        json_body(resp).await
    };
    assert_eq!(jobs["jobs"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn add_feed_rejects_bad_url_and_upstream_error() {
    let h = harness().await;
    let resp = send(
        &h.app,
        json_request("POST", "/api/feeds", serde_json::json!({"rss_url": "not a url"})),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    h.fetcher.push_err("upstream down");
    let resp = send(
        &h.app,
        json_request("POST", "/api/feeds", serde_json::json!({"rss_url": "https://up/rss"})),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn adding_existing_feed_refreshes_instead_of_duplicating() {
    let h = harness().await;
    let first = add_feed(&h, parsed_feed("Show", vec![ep("g1", "One", 1)])).await;
    h.fetcher.push_not_modified();
    let resp = send(
        &h.app,
        json_request("POST", "/api/feeds", serde_json::json!({"rss_url": "https://up/rss"})),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let second = json_body(resp).await;
    assert_eq!(second["id"], first["id"]);
    assert_eq!(h.fetcher.calls.lock().unwrap().len(), 2);
    let feeds = {
        let resp = send(
            &h.app,
            Request::builder().uri("/api/feeds").body(Body::empty()).unwrap(),
        )
        .await;
        json_body(resp).await
    };
    assert_eq!(feeds["feeds"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn refresh_feed_handles_not_modified_and_new_episodes() {
    let h = harness().await;
    let feed = add_feed(&h, parsed_feed("Test Show", vec![ep("g1", "One", 1)])).await;
    let feed_id = feed["id"].as_i64().unwrap();
    assert_eq!(feed["last_changed_at"], "2023-11-14T22:13:20.000Z");

    h.clock.set(ts(100));
    h.fetcher.push_not_modified();
    let resp = send(
        &h.app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/feeds/{feed_id}/refresh"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let unchanged = json_body(resp).await;
    assert_eq!(unchanged["last_changed_at"], feed["last_changed_at"]);
    {
        let calls = h.fetcher.calls.lock().unwrap();
        assert_eq!(calls[1].1.as_deref(), Some("etag-1"));
        assert_eq!(calls[1].2.as_deref(), Some("LM-1"));
    }

    h.clock.set(ts(200));
    h.fetcher.push_ok(
        parsed_feed(
            "Renamed Show",
            vec![ep("g1", "One", 1), ep("g2", "Two", 5)],
        ),
        Some("etag-2"),
        None,
    );
    let resp = send(
        &h.app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/feeds/{feed_id}/refresh"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let updated = json_body(resp).await;
    assert_eq!(updated["title"], "Renamed Show");
    assert_eq!(updated["episode_count"], 2);
    assert_eq!(updated["last_changed_at"], "2023-11-14T22:16:40.000Z");

    let jobs = {
        let resp = send(
            &h.app,
            Request::builder().uri("/api/jobs").body(Body::empty()).unwrap(),
        )
        .await;
        json_body(resp).await
    };
    let titles: Vec<_> = jobs["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|j| j["episode_title"].as_str())
        .collect();
    assert_eq!(titles, vec!["Two"]);
}

#[tokio::test]
async fn episode_process_route_enqueues_jobs() {
    let h = harness().await;
    let feed = add_feed(
        &h,
        parsed_feed("Show", vec![ep("g1", "One", 1), ep("g2", "Two", 2)]),
    )
    .await;
    let feed_id = feed["id"].as_i64().unwrap();
    let episodes = {
        let resp = send(
            &h.app,
            Request::builder()
                .uri(format!("/api/feeds/{feed_id}/episodes"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        json_body(resp).await
    };
    let old_id = episodes["episodes"][1]["id"].as_i64().unwrap();

    let resp = send(
        &h.app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/episodes/{old_id}/process"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::ACCEPTED);
    let job = json_body(resp).await;
    assert_eq!(job["episode_id"], old_id);
    assert_eq!(job["status"], "queued");

    let missing = send(
        &h.app,
        Request::builder()
            .method("POST")
            .uri("/api/episodes/9999/process")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn jobs_can_be_listed_and_cancelled() {
    let h = harness().await;
    add_feed_with(
        &h,
        parsed_feed("Show", vec![ep("g1", "One", 1)]),
        serde_json::json!({"rss_url": "https://up/rss", "backfill": "all"}),
    )
    .await;
    let jobs = {
        let resp = send(
            &h.app,
            Request::builder().uri("/api/jobs").body(Body::empty()).unwrap(),
        )
        .await;
        json_body(resp).await
    };
    let job_id = jobs["jobs"][0]["id"].as_str().unwrap().to_string();
    let episode_id = jobs["jobs"][0]["episode_id"].as_i64().unwrap();

    let resp = send(
        &h.app,
        Request::builder()
            .method("POST")
            .uri(format!("/api/jobs/{job_id}/cancel"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let cancelled = json_body(resp).await;
    assert_eq!(cancelled["status"], "cancelled");

    let episode = h.state.store.get_episode(episode_id).await.unwrap().unwrap();
    assert_eq!(episode.status.as_str(), "idle");

    let missing = send(
        &h.app,
        Request::builder()
            .method("POST")
            .uri("/api/jobs/nope/cancel")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn delete_feed_and_missing_routes() {
    let h = harness().await;
    let feed = add_feed(&h, parsed_feed("Show", vec![ep("g1", "One", 1)])).await;
    let feed_id = feed["id"].as_i64().unwrap();

    let resp = send(
        &h.app,
        Request::builder()
            .method("DELETE")
            .uri(format!("/api/feeds/{feed_id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    let again = send(
        &h.app,
        Request::builder()
            .method("DELETE")
            .uri(format!("/api/feeds/{feed_id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(again.status(), StatusCode::NOT_FOUND);

    let missing_eps = send(
        &h.app,
        Request::builder()
            .uri(format!("/api/feeds/{feed_id}/episodes"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(missing_eps.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn config_get_put_redacts_secrets_and_validates() {
    let env: BTreeMap<String, String> = [("BLOOPFEED_LLM_MODEL".to_string(), "env-model".to_string())].into();
    let (config, _) = Config::load(None, &env).unwrap();
    let h = harness_with(config, env).await;

    let resp = send(
        &h.app,
        Request::builder().uri("/api/config").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["config"]["llm"]["model"], "env-model");
    assert_eq!(body["config"]["llm"]["api_key"], serde_json::Value::Null);
    let locked: Vec<_> = body["locked"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert!(locked.contains(&"llm.model"));

    let resp = send(
        &h.app,
        json_request(
            "PUT",
            "/api/config",
            serde_json::json!({"processing": {"min_confidence": 0.5}, "llm": {"api_key": "secret-key"}}),
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let updated = json_body(resp).await;
    assert_eq!(updated["config"]["processing"]["min_confidence"], 0.5);
    assert_eq!(updated["config"]["llm"]["api_key"], serde_json::Value::Null);
    assert_eq!(updated["config"]["llm"]["api_key_set"], true);
    assert!(!updated.to_string().contains("secret-key"));
    assert_eq!(h.state.config.read().unwrap().processing.min_confidence, 0.5);

    let stored = h.state.store.get_setting("config").await.unwrap().unwrap();
    assert!(stored.contains("secret-key"));

    let bad = send(
        &h.app,
        json_request(
            "PUT",
            "/api/config",
            serde_json::json!({"processing": {"chunk_segments": 10, "overlap_segments": 10}}),
        ),
    )
    .await;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    let err = json_body(bad).await;
    assert!(err["error"].as_str().unwrap().contains("overlap_segments"));
    assert_eq!(h.state.config.read().unwrap().processing.min_confidence, 0.5);

    let bad_patch = send(
        &h.app,
        json_request("PUT", "/api/config", serde_json::json!([1, 2])),
    )
    .await;
    assert_eq!(bad_patch.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn rss_route_renders_feed_and_supports_etag_304() {
    let h = harness().await;
    let feed = add_feed(
        &h,
        parsed_feed("Test Show", vec![ep("g1", "Old", 1), ep("g2", "New", 2)]),
    )
    .await;
    let feed_uuid = feed["uuid"].as_str().unwrap().to_string();
    let feed_id = feed["id"].as_i64().unwrap();
    let episodes = {
        let resp = send(
            &h.app,
            Request::builder()
                .uri(format!("/api/feeds/{feed_id}/episodes"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        json_body(resp).await
    };
    let new_id = episodes["episodes"][0]["id"].as_i64().unwrap();
    let new_uuid = episodes["episodes"][0]["uuid"].as_str().unwrap().to_string();
    let old_uuid = episodes["episodes"][1]["uuid"].as_str().unwrap().to_string();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.mp3");
    tokio::fs::write(&path, b"ID3fake-mp3").await.unwrap();
    h.state
        .store
        .save_episode_result(
            new_id,
            path.to_str().unwrap(),
            42.0,
            &Transcript::new(vec![]),
            &[],
        )
        .await
        .unwrap();

    let resp = send(
        &h.app,
        Request::builder()
            .uri(format!("/feeds/{feed_uuid}/rss.xml"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let etag = resp.headers().get(header::ETAG).unwrap().to_str().unwrap().to_string();
    assert!(resp.headers().get(header::LAST_MODIFIED).is_some());
    assert!(resp
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("application/rss+xml"));
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let xml = String::from_utf8(body.to_vec()).unwrap();
    assert!(xml.contains("[bloopfeed] Test Show"));
    assert!(xml.contains(&format!("/audio/{new_uuid}.mp3")));
    assert!(xml.contains("New"));
    assert!(!xml.contains(">Old<"));

    let resp = send(
        &h.app,
        Request::builder()
            .uri(format!("/feeds/{feed_uuid}/rss.xml"))
            .header(header::IF_NONE_MATCH, &etag)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NOT_MODIFIED);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    assert!(body.is_empty());

    h.state.config.write().unwrap().processing.include_unprocessed = true;
    let resp = send(
        &h.app,
        Request::builder()
            .uri(format!("/feeds/{feed_uuid}/rss.xml"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let xml = String::from_utf8(body.to_vec()).unwrap();
    assert!(xml.contains("Old"));
    assert!(xml.contains(&format!("/audio/{old_uuid}.mp3")));

    let missing = send(
        &h.app,
        Request::builder()
            .uri("/feeds/nope/rss.xml")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rss_route_includes_episodes_once_processing_finishes() {
    let h = harness().await;
    let feed = add_feed(
        &h,
        parsed_feed("Test Show", vec![ep("g1", "Old", 1), ep("g2", "New", 2)]),
    )
    .await;
    let feed_uuid = feed["uuid"].as_str().unwrap().to_string();
    let feed_id = feed["id"].as_i64().unwrap();
    let episodes = {
        let resp = send(
            &h.app,
            Request::builder()
                .uri(format!("/api/feeds/{feed_id}/episodes"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        json_body(resp).await
    };
    let old_id = episodes["episodes"][1]["id"].as_i64().unwrap();
    assert_eq!(episodes["episodes"][1]["title"], "Old");

    let fetch_rss = || async {
        let resp = send(
            &h.app,
            Request::builder()
                .uri(format!("/feeds/{feed_uuid}/rss.xml"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        let body = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        String::from_utf8(body.to_vec()).unwrap()
    };

    let xml = fetch_rss().await;
    assert!(!xml.contains("<item>"));
    assert!(!xml.contains(">Old<"));

    // The worker finishes "Old": the feed must include it.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.mp3");
    tokio::fs::write(&path, b"ID3fake-mp3").await.unwrap();
    h.state
        .store
        .save_episode_result(
            old_id,
            path.to_str().unwrap(),
            42.0,
            &Transcript::new(vec![]),
            &[],
        )
        .await
        .unwrap();

    let xml = fetch_rss().await;
    assert!(xml.contains(">Old<"));
    assert!(!xml.contains(">New<"));
}

#[tokio::test]
async fn audio_route_serves_processed_file_ranges_and_upstream_redirect() {
    let h = harness().await;
    let feed = add_feed(
        &h,
        parsed_feed("Show", vec![ep("g1", "Old", 1), ep("g2", "New", 2)]),
    )
    .await;
    let feed_id = feed["id"].as_i64().unwrap();
    let episodes = {
        let resp = send(
            &h.app,
            Request::builder()
                .uri(format!("/api/feeds/{feed_id}/episodes"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        json_body(resp).await
    };
    let new_id = episodes["episodes"][0]["id"].as_i64().unwrap();
    let new_uuid = episodes["episodes"][0]["uuid"].as_str().unwrap().to_string();
    let old_uuid = episodes["episodes"][1]["uuid"].as_str().unwrap().to_string();

    let resp = send(
        &h.app,
        Request::builder()
            .uri(format!("/audio/{new_uuid}.mp3"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("processed.mp3");
    let content = b"ID3fake-mp3-payload";
    tokio::fs::write(&path, content).await.unwrap();
    h.state
        .store
        .save_episode_result(new_id, path.to_str().unwrap(), 42.0, &Transcript::new(vec![]), &[])
        .await
        .unwrap();

    let resp = send(
        &h.app,
        Request::builder()
            .uri(format!("/audio/{new_uuid}.mp3"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get(header::CONTENT_TYPE).unwrap().to_str().unwrap(),
        "audio/mpeg"
    );
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&body[..], content);

    let resp = send(
        &h.app,
        Request::builder()
            .uri(format!("/audio/{new_uuid}.mp3"))
            .header(header::RANGE, "bytes=0-3")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
    let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&body[..], b"ID3f");

    h.state.config.write().unwrap().processing.include_unprocessed = true;
    let resp = send(
        &h.app,
        Request::builder()
            .uri(format!("/audio/{old_uuid}.mp3"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        resp.headers().get(header::LOCATION).unwrap().to_str().unwrap(),
        "https://cdn/g1.mp3"
    );

    let missing = send(
        &h.app,
        Request::builder()
            .uri("/audio/nope.mp3")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn auth_protects_api_and_keeps_feed_public() {
    let mut config = Config::default();
    config.auth.required = true;
    config.processing.include_unprocessed = true;
    let h = harness_with(config, BTreeMap::new()).await;
    h.state
        .store
        .set_admin("admin", &hash_password("secret").unwrap())
        .await
        .unwrap();

    let resp = send(
        &h.app,
        Request::builder().uri("/api/feeds").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    let me = send(
        &h.app,
        Request::builder().uri("/api/me").body(Body::empty()).unwrap(),
    )
    .await;
    let body = json_body(me).await;
    assert_eq!(body["authenticated"], false);
    assert_eq!(body["username"], serde_json::Value::Null);

    let bad = send(
        &h.app,
        json_request("POST", "/api/login", serde_json::json!({"username": "admin", "password": "wrong"})),
    )
    .await;
    assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);

    let good = send(
        &h.app,
        json_request("POST", "/api/login", serde_json::json!({"username": "admin", "password": "secret"})),
    )
    .await;
    assert_eq!(good.status(), StatusCode::OK);
    let set_cookie = good.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap().to_string();
    assert!(set_cookie.starts_with("bloopfeed_session="));
    let cookie = set_cookie.split(';').next().unwrap().to_string();

    let resp = send(
        &h.app,
        Request::builder()
            .uri("/api/feeds")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let me = send(
        &h.app,
        Request::builder()
            .uri("/api/me")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let body = json_body(me).await;
    assert_eq!(body["authenticated"], true);
    assert_eq!(body["username"], "admin");

    h.fetcher.push_ok(parsed_feed("Show", vec![ep("g1", "One", 1)]), None, None);
    let resp = send(
        &h.app,
        Request::builder()
            .method("POST")
            .uri("/api/feeds")
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"rss_url":"https://up/rss"}"#))
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let feed = json_body(resp).await;
    let feed_uuid = feed["uuid"].as_str().unwrap().to_string();

    let public_rss = send(
        &h.app,
        Request::builder()
            .uri(format!("/feeds/{feed_uuid}/rss.xml"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(public_rss.status(), StatusCode::OK);
    let rss_body = axum::body::to_bytes(public_rss.into_body(), usize::MAX)
        .await
        .unwrap();
    let rss_xml = String::from_utf8(rss_body.to_vec()).unwrap();
    let enclosure_prefix = "http://localhost:8080/audio/";
    let enclosure = rss_xml
        .split("url=\"")
        .skip(1)
        .find(|part| part.starts_with(enclosure_prefix))
        .and_then(|part| part.split('"').next())
        .expect("RSS carries an enclosure URL");
    let audio = send(
        &h.app,
        Request::builder()
            .uri(enclosure.trim_start_matches("http://localhost:8080"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(audio.status(), StatusCode::TEMPORARY_REDIRECT);

    let logout = send(
        &h.app,
        Request::builder()
            .method("POST")
            .uri("/api/logout")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(logout.status(), StatusCode::NO_CONTENT);

    let after_logout = send(
        &h.app,
        Request::builder()
            .uri("/api/feeds")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(after_logout.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn feed_tokens_are_shown_once_and_can_be_revoked() {
    let h = harness().await;
    let feed = add_feed(&h, parsed_feed("Show", vec![ep("g1", "One", 1)])).await;
    let feed_id = feed["id"].as_i64().unwrap();
    let feed_uuid = feed["uuid"].as_str().unwrap();

    let resp = send(
        &h.app,
        json_request(
            "POST",
            &format!("/api/feeds/{feed_id}/tokens"),
            serde_json::json!({"label": "phone"}),
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created = json_body(resp).await;
    assert_eq!(created["label"], "phone");
    let token = created["token"].as_str().unwrap().to_string();
    let feed_url = created["feed_url"].as_str().unwrap().to_string();
    assert!(feed_url.contains(&format!("/feeds/{feed_uuid}/rss.xml?token={token}")));
    let token_id = created["id"].as_i64().unwrap();

    let record = h
        .state
        .store
        .verify_feed_token(&hash_token(&token), ts(0))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(record.feed_id, Some(feed_id));

    let resp = send(
        &h.app,
        Request::builder()
            .method("DELETE")
            .uri(format!("/api/feed-tokens/{token_id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
    assert!(h
        .state
        .store
        .verify_feed_token(&hash_token(&token), ts(1))
        .await
        .unwrap()
        .is_none());

    let again = send(
        &h.app,
        Request::builder()
            .method("DELETE")
            .uri(format!("/api/feed-tokens/{token_id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(again.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn podcast_search_queries_the_catalog_and_caches_by_normalized_query() {
    let h = harness().await;
    let resp = send(
        &h.app,
        Request::builder()
            .uri("/api/podcasts/search?q=hard%20fork")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["query"], "hard fork");
    assert_eq!(body["results"][0]["title"], "Search: hard fork");
    assert_eq!(body["results"][0]["feed_url"], "https://feeds.simplecast.com/6HKOhNgS");
    assert_eq!(body["results"][0]["episode_count"], 48);
    assert_eq!(h.catalog.calls(), vec!["hard fork"]);

    let resp = send(
        &h.app,
        Request::builder()
            .uri("/api/podcasts/search?q=%20HARD%20Fork%20")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(h.catalog.calls(), vec!["hard fork"]);

    h.clock.set(ts(7200));
    let resp = send(
        &h.app,
        Request::builder()
            .uri("/api/podcasts/search?q=hard%20fork")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(h.catalog.calls(), vec!["hard fork", "hard fork"]);
}

#[tokio::test]
async fn podcast_search_without_query_returns_trending_results() {
    let h = harness().await;
    let resp = send(
        &h.app,
        Request::builder()
            .uri("/api/podcasts/search")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["query"], "");
    assert_eq!(body["results"][0]["title"], "Search: ");
    assert_eq!(h.catalog.calls(), vec![""]);
}

#[tokio::test]
async fn podcast_discover_returns_enriched_catalog_results() {
    let h = harness().await;
    let resp = send(
        &h.app,
        Request::builder()
            .uri("/api/podcasts/discover")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["results"][0]["title"], "Search: ");
    assert_eq!(body["results"][0]["release_date"], "2026-12-01T00:00:00Z");
    assert_eq!(h.catalog.calls(), vec![""]);
}

#[tokio::test]
async fn catalog_episodes_reads_the_cached_feed_and_returns_latest_first() {
    let h = harness().await;
    let show = CatalogPodcast {
        id: "1528594034".to_string(),
        title: "Hard Fork".to_string(),
        author: "The New York Times".to_string(),
        category: Some("Technology".to_string()),
        episode_count: Some(2),
        image_url: None,
        feed_url: "https://feeds.simplecast.com/6HKOhNgS".to_string(),
        release_date: None,
    };
    h.state
        .store
        .record_catalog_search("catalog", &[show], ts(0))
        .await
        .unwrap();
    h.fetcher.push_ok(parsed_feed("Hard Fork", vec![ep("old", "Old Episode", 1), ep("new", "New Episode", 2)]), None, None);

    let resp = send(
        &h.app,
        Request::builder()
            .uri("/api/podcasts/1528594034/episodes")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["episodes"][0]["title"], "New Episode");
    assert_eq!(body["episodes"][1]["title"], "Old Episode");
    assert_eq!(body["episodes"][0]["duration_secs"], 120.0);
    assert_eq!(body["episodes"][0]["release_date"], "2024-01-02T12:00:00Z");

    let resp = send(
        &h.app,
        Request::builder()
            .uri("/api/podcasts/missing/episodes")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn named_endpoints_resolve_urls_redact_keys_and_preserve_keys_on_update() {
    let h = harness().await;
    let resp = send(
        &h.app,
        json_request(
            "PUT",
            "/api/config",
            serde_json::json!({
                "endpoints": [{
                    "id": "local",
                    "name": "Local server",
                    "base_url": "http://local:8080/v1",
                    "api_key": "endpoint-secret"
                }],
                "llm": {"endpoint_id": "local", "model": "model-a"},
                "transcribe": {"endpoint_id": "local", "model": "model-b"}
            }),
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["config"]["llm"]["base_url"], "http://local:8080/v1");
    assert_eq!(body["config"]["llm"]["api_key_set"], true);
    assert_eq!(body["config"]["transcribe"]["base_url"], "http://local:8080/v1");
    assert_eq!(body["config"]["endpoints"][0]["api_key"], serde_json::Value::Null);
    assert_eq!(body["config"]["endpoints"][0]["api_key_set"], true);
    assert!(!body.to_string().contains("endpoint-secret"));
    {
        let config = h.state.config.read().unwrap();
        assert_eq!(config.llm.api_key.as_deref(), Some("endpoint-secret"));
        assert_eq!(config.endpoints[0].api_key.as_deref(), Some("endpoint-secret"));
    }

    let resp = send(
        &h.app,
        json_request(
            "PUT",
            "/api/config",
            serde_json::json!({
                "endpoints": [{
                    "id": "local",
                    "name": "Renamed local",
                    "base_url": "http://local:8080/v1"
                }]
            }),
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["config"]["endpoints"][0]["name"], "Renamed local");
    assert_eq!(body["config"]["endpoints"][0]["api_key_set"], true);
    {
        let config = h.state.config.read().unwrap();
        assert_eq!(config.endpoints[0].api_key.as_deref(), Some("endpoint-secret"));
        assert_eq!(config.llm.api_key.as_deref(), Some("endpoint-secret"));
    }

    let bad = send(
        &h.app,
        json_request(
            "PUT",
            "/api/config",
            serde_json::json!({"llm": {"endpoint_id": "missing"}}),
        ),
    )
    .await;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn endpoint_models_use_stored_or_explicit_endpoint_details() {
    let h = harness().await;
    let resp = send(
        &h.app,
        json_request(
            "PUT",
            "/api/config",
            serde_json::json!({
                "endpoints": [{
                    "id": "local",
                    "name": "Local server",
                    "base_url": "http://local:8080/v1",
                    "api_key": "endpoint-secret"
                }],
                "llm": {"endpoint_id": "local", "model": "model-a"},
                "transcribe": {"endpoint_id": "local", "model": "model-b"}
            }),
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = send(
        &h.app,
        json_request("POST", "/api/endpoints/models", serde_json::json!({"endpoint_id": "local"})),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(json_body(resp).await["models"], serde_json::json!(["model-a", "model-b"]));
    assert_eq!(
        h.model_lister.calls(),
        vec![("http://local:8080/v1".to_string(), Some("endpoint-secret".to_string()))]
    );

    let resp = send(
        &h.app,
        json_request(
            "POST",
            "/api/endpoints/models",
            serde_json::json!({
                "endpoint_id": "local",
                "base_url": "http://edited:9000/v1",
                "api_key": "new-key"
            }),
        ),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        h.model_lister.calls()[1],
        ("http://edited:9000/v1".to_string(), Some("new-key".to_string()))
    );

    let resp = send(
        &h.app,
        json_request("POST", "/api/endpoints/models", serde_json::json!({"target": "llm"})),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        h.model_lister.calls()[2],
        ("http://local:8080/v1".to_string(), Some("endpoint-secret".to_string()))
    );

    let bad = send(
        &h.app,
        json_request("POST", "/api/endpoints/models", serde_json::json!({})),
    )
    .await;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    *h.model_lister.fail.lock().unwrap() = true;
    let failed = send(
        &h.app,
        json_request("POST", "/api/endpoints/models", serde_json::json!({"endpoint_id": "local"})),
    )
    .await;
    assert_eq!(failed.status(), StatusCode::BAD_GATEWAY);
    assert!(json_body(failed).await["error"]
        .as_str()
        .unwrap()
        .contains("upstream model list failed"));
}

#[tokio::test]
async fn ui_fallback_serves_static_assets_and_spa_routes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "<html>bloopfeed app</html>").unwrap();
    std::fs::create_dir_all(dir.path().join("_app")).unwrap();
    std::fs::write(dir.path().join("_app/app.js"), "console.log('app')").unwrap();
    let h = harness_with_web_dir(dir.path().to_path_buf()).await;

    for path in ["/", "/settings", "/feeds/12", "/login"] {
        let resp = send(
            &h.app,
            Request::builder().uri(path).body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(resp.status(), StatusCode::OK, "path {path}");
        assert!(axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .starts_with(b"<html>bloopfeed app"));
    }

    let resp = send(
        &h.app,
        Request::builder().uri("/_app/app.js").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap(),
        b"console.log('app')".as_slice()
    );

    let missing_asset = send(
        &h.app,
        Request::builder().uri("/_app/missing.js").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(missing_asset.status(), StatusCode::NOT_FOUND);

    let missing_api = send(
        &h.app,
        Request::builder().uri("/api/unknown").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(missing_api.status(), StatusCode::NOT_FOUND);
}
