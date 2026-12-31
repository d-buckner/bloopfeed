use chrono::{DateTime, TimeZone, Utc};
use bloopfeed_core::feed::EpisodeInput;
use bloopfeed_core::jobs::{JobStatus, RetryPolicy};
use bloopfeed_core::time::TimeRange;
use bloopfeed_core::transcript::{Transcript, TranscriptSegment};
use bloopfeed_store::{
    CatalogPodcast, NewFeed, NewFeedToken, NewSession, Store,
};
use tempfile::TempDir;

fn ts(secs: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(1_700_000_000 + secs, 0).unwrap()
}

struct TestDb {
    _dir: TempDir,
    store: Store,
}

async fn db() -> TestDb {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = Store::connect(&path).await.unwrap();
    TestDb { _dir: dir, store }
}

fn new_feed(url: &str) -> NewFeed {
    NewFeed {
        rss_url: url.to_string(),
        title: "Test Show".to_string(),
        description: Some("desc".to_string()),
        author: Some("author".to_string()),
        image_url: Some("https://img/logo.png".to_string()),
        language: Some("en".to_string()),
        title_exclude: None,
        auto_whitelist_new_episodes: None,
    }
}

fn episode(guid: &str, day: i64) -> EpisodeInput {
    EpisodeInput {
        guid: guid.to_string(),
        download_url: format!("https://cdn/{guid}.mp3"),
        title: format!("Episode {guid}"),
        description: Some("description".to_string()),
        release_date: Some(ts(day * 86400)),
        duration_secs: Some(120.0),
        image_url: Some("https://img/ep.png".to_string()),
    }
}

#[tokio::test]
async fn store_runs_migrations_and_maps_errors() {
    let db = db().await;
    assert!(db.store.list_feeds().await.unwrap().is_empty());
}

#[tokio::test]
async fn feeds_crud_and_unique_url() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    assert_eq!(feed.title, "Test Show");
    assert!(!feed.uuid.is_empty());
    assert_eq!(feed.last_changed_at, ts(0));

    assert!(db.store.insert_feed(&new_feed("https://a/rss"), ts(1)).await.is_err());

    let by_uuid = db.store.get_feed_by_uuid(&feed.uuid).await.unwrap().unwrap();
    assert_eq!(by_uuid.id, feed.id);
    let by_url = db.store.get_feed_by_url("https://a/rss").await.unwrap().unwrap();
    assert_eq!(by_url.id, feed.id);
    assert!(db.store.get_feed(999).await.unwrap().is_none());

    let mut meta = feed.meta();
    meta.title = "Renamed".to_string();
    db.store.update_feed_meta(feed.id, &meta, true, ts(10)).await.unwrap();
    let updated = db.store.get_feed(feed.id).await.unwrap().unwrap();
    assert_eq!(updated.title, "Renamed");
    assert_eq!(updated.last_changed_at, ts(10));

    db.store
        .update_feed_fetch_state(feed.id, Some("etag-1"), Some("mod-1"), ts(20))
        .await
        .unwrap();
    let fetched = db.store.get_feed(feed.id).await.unwrap().unwrap();
    assert_eq!(fetched.etag.as_deref(), Some("etag-1"));
    assert_eq!(fetched.last_modified.as_deref(), Some("mod-1"));
    assert_eq!(fetched.last_fetched_at, Some(ts(20)));
    assert_eq!(fetched.last_changed_at, ts(10));

    assert_eq!(db.store.list_feeds().await.unwrap().len(), 1);
    assert!(db.store.delete_feed(feed.id).await.unwrap());
    assert!(!db.store.delete_feed(feed.id).await.unwrap());
    assert!(db.store.list_feeds().await.unwrap().is_empty());
}

#[tokio::test]
async fn episodes_insert_list_and_update() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let old = db
        .store
        .insert_episode(feed.id, "uuid-old", &episode("g1", 1), true)
        .await
        .unwrap();
    let new = db
        .store
        .insert_episode(feed.id, "uuid-new", &episode("g2", 2), false)
        .await
        .unwrap();
    assert_eq!(old.status, bloopfeed_core::feed::EpisodeStatus::Idle);
    assert!(old.whitelisted);
    assert!(!new.whitelisted);

    let list = db.store.list_episodes(feed.id).await.unwrap();
    assert_eq!(list.iter().map(|e| e.guid.as_str()).collect::<Vec<_>>(), vec!["g2", "g1"]);
    assert_eq!(
        db.store.get_episode_by_uuid("uuid-old").await.unwrap().unwrap().id,
        old.id
    );
    assert!(db.store.get_episode(999).await.unwrap().is_none());

    db.store.set_whitelisted(new.id, true).await.unwrap();
    assert!(db.store.get_episode(new.id).await.unwrap().unwrap().whitelisted);

    let mut changed = episode("g1", 1);
    changed.title = "New title".to_string();
    changed.guid = "g1-healed".to_string();
    db.store.update_episode_from_input(old.id, &changed).await.unwrap();
    let healed = db.store.get_episode(old.id).await.unwrap().unwrap();
    assert_eq!(healed.title, "New title");
    assert_eq!(healed.guid, "g1-healed");

    db.store.set_episode_status(old.id, bloopfeed_core::feed::EpisodeStatus::Queued).await.unwrap();
    assert_eq!(
        db.store.get_episode(old.id).await.unwrap().unwrap().status.as_str(),
        "queued"
    );
}

#[tokio::test]
async fn episode_result_round_trips_transcript_and_ads() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep = db
        .store
        .insert_episode(feed.id, "uuid-1", &episode("g1", 1), true)
        .await
        .unwrap();

    let transcript = Transcript {
        language: Some("en".to_string()),
        segments: vec![TranscriptSegment {
            start: 0.0,
            end: 5.0,
            text: "hello".to_string(),
        }],
    };
    let ads = vec![
        TimeRange::new(2.0, 4.0).unwrap(),
        TimeRange::new(10.0, 12.5).unwrap(),
    ];
    db.store
        .save_episode_result(ep.id, "processed.mp3", 88.0, &transcript, &ads)
        .await
        .unwrap();

    let loaded = db.store.get_episode(ep.id).await.unwrap().unwrap();
    assert_eq!(loaded.processed_audio_path.as_deref(), Some("processed.mp3"));
    assert_eq!(loaded.processed_duration_secs, Some(88.0));
    assert_eq!(loaded.transcript, Some(transcript));
    assert_eq!(loaded.ad_ranges, Some(ads));
    assert_eq!(loaded.status, bloopfeed_core::feed::EpisodeStatus::Ready);
}

#[tokio::test]
async fn enqueue_job_is_idempotent_for_active_episode() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep = db
        .store
        .insert_episode(feed.id, "uuid-1", &episode("g1", 1), true)
        .await
        .unwrap();

    let a = db.store.enqueue_job(ep.id, 3, ts(0)).await.unwrap();
    let b = db.store.enqueue_job(ep.id, 3, ts(5)).await.unwrap();
    assert_eq!(a.id, b.id);
    assert_eq!(a.status, JobStatus::Queued);
    assert_eq!(
        db.store.get_episode(ep.id).await.unwrap().unwrap().status,
        bloopfeed_core::feed::EpisodeStatus::Queued
    );
    assert_eq!(db.store.list_jobs(10).await.unwrap().len(), 1);

    db.store.claim_next_job(ts(10), 600).await.unwrap().unwrap();
    db.store.complete_job(&a.id, ts(20)).await.unwrap();
    let c = db.store.enqueue_job(ep.id, 3, ts(30)).await.unwrap();
    assert_ne!(c.id, a.id);
    assert_eq!(db.store.list_jobs(10).await.unwrap().len(), 2);
}

#[tokio::test]
async fn claim_job_and_reclaim_expired_lease() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep = db
        .store
        .insert_episode(feed.id, "uuid-1", &episode("g1", 1), true)
        .await
        .unwrap();
    let job = db.store.enqueue_job(ep.id, 3, ts(0)).await.unwrap();

    let claimed = db.store.claim_next_job(ts(0), 600).await.unwrap().unwrap();
    assert_eq!(claimed.id, job.id);
    assert_eq!(claimed.status, JobStatus::Running);
    assert_eq!(claimed.attempts, 1);
    assert_eq!(claimed.lease_until, Some(ts(600)));
    assert_eq!(
        db.store.get_episode(ep.id).await.unwrap().unwrap().status,
        bloopfeed_core::feed::EpisodeStatus::Processing
    );

    assert!(db.store.claim_next_job(ts(1), 600).await.unwrap().is_none());

    let reclaimed = db.store.claim_next_job(ts(600), 600).await.unwrap().unwrap();
    assert_eq!(reclaimed.id, job.id);
    assert_eq!(reclaimed.attempts, 2);
}

#[tokio::test]
async fn fail_job_retries_with_backoff_then_fails() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep = db
        .store
        .insert_episode(feed.id, "uuid-1", &episode("g1", 1), true)
        .await
        .unwrap();
    let job = db.store.enqueue_job(ep.id, 2, ts(0)).await.unwrap();
    let policy = RetryPolicy {
        max_attempts: 2,
        base_delay_secs: 30,
        max_delay_secs: 100,
    };

    db.store.claim_next_job(ts(0), 600).await.unwrap().unwrap();
    let retried = db.store.fail_job(&job.id, "boom", ts(1), &policy).await.unwrap();
    assert_eq!(retried.status, JobStatus::Queued);
    assert_eq!(retried.available_at, ts(31));
    assert_eq!(retried.attempts, 1);
    assert_eq!(retried.error.as_deref(), Some("boom"));
    assert_eq!(
        db.store.get_episode(ep.id).await.unwrap().unwrap().status,
        bloopfeed_core::feed::EpisodeStatus::Queued
    );
    assert!(db.store.claim_next_job(ts(30), 600).await.unwrap().is_none());

    db.store.claim_next_job(ts(31), 600).await.unwrap().unwrap();
    let failed = db.store.fail_job(&job.id, "boom again", ts(32), &policy).await.unwrap();
    assert_eq!(failed.status, JobStatus::Failed);
    assert_eq!(failed.attempts, 2);
    assert!(failed.lease_until.is_none());
    assert_eq!(
        db.store.get_episode(ep.id).await.unwrap().unwrap().status,
        bloopfeed_core::feed::EpisodeStatus::Failed
    );
    assert!(db.store.claim_next_job(ts(10000), 600).await.unwrap().is_none());
}

#[tokio::test]
async fn complete_job_marks_job_and_episode_ready() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep = db
        .store
        .insert_episode(feed.id, "uuid-1", &episode("g1", 1), true)
        .await
        .unwrap();
    let job = db.store.enqueue_job(ep.id, 3, ts(0)).await.unwrap();
    db.store.claim_next_job(ts(0), 600).await.unwrap().unwrap();
    db.store.update_job_progress(&job.id, 50.0, "classify").await.unwrap();
    let mid = db.store.get_job(&job.id).await.unwrap().unwrap();
    assert_eq!(mid.progress, 50.0);
    assert_eq!(mid.step.as_deref(), Some("classify"));

    db.store
        .save_episode_result(ep.id, "out.mp3", 42.0, &Transcript::new(vec![]), &[])
        .await
        .unwrap();
    db.store.complete_job(&job.id, ts(10)).await.unwrap();
    let done = db.store.get_job(&job.id).await.unwrap().unwrap();
    assert_eq!(done.status, JobStatus::Succeeded);
    assert_eq!(done.progress, 100.0);
    assert!(done.lease_until.is_none());
    assert_eq!(
        db.store.get_episode(ep.id).await.unwrap().unwrap().status,
        bloopfeed_core::feed::EpisodeStatus::Ready
    );
}

#[tokio::test]
async fn cancel_job_stops_work_and_returns_episode_to_idle() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep = db
        .store
        .insert_episode(feed.id, "uuid-1", &episode("g1", 1), true)
        .await
        .unwrap();
    let job = db.store.enqueue_job(ep.id, 3, ts(0)).await.unwrap();
    db.store.claim_next_job(ts(0), 600).await.unwrap().unwrap();

    assert!(db.store.cancel_job(&job.id, ts(1)).await.unwrap());
    let cancelled = db.store.get_job(&job.id).await.unwrap().unwrap();
    assert_eq!(cancelled.status, JobStatus::Cancelled);
    assert!(cancelled.lease_until.is_none());
    assert_eq!(
        db.store.get_episode(ep.id).await.unwrap().unwrap().status,
        bloopfeed_core::feed::EpisodeStatus::Idle
    );
    assert!(!db.store.cancel_job(&job.id, ts(2)).await.unwrap());
    assert!(db.store.claim_next_job(ts(1000), 600).await.unwrap().is_none());
}

#[tokio::test]
async fn cancel_active_job_for_episode_returns_job_id() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep = db
        .store
        .insert_episode(feed.id, "uuid-1", &episode("g1", 1), true)
        .await
        .unwrap();
    let job = db.store.enqueue_job(ep.id, 3, ts(0)).await.unwrap();
    let cancelled = db.store.cancel_active_job_for_episode(ep.id, ts(1)).await.unwrap();
    assert_eq!(cancelled.as_deref(), Some(job.id.as_str()));
    assert!(db.store.cancel_active_job_for_episode(ep.id, ts(2)).await.unwrap().is_none());
}

#[tokio::test]
async fn jobs_can_be_claimed_after_failure_requeue_order() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep1 = db.store.insert_episode(feed.id, "u1", &episode("g1", 1), true).await.unwrap();
    let ep2 = db.store.insert_episode(feed.id, "u2", &episode("g2", 2), true).await.unwrap();
    let job1 = db.store.enqueue_job(ep1.id, 3, ts(0)).await.unwrap();
    let job2 = db.store.enqueue_job(ep2.id, 3, ts(0)).await.unwrap();
    db.store.claim_next_job(ts(0), 600).await.unwrap().unwrap();
    let policy = RetryPolicy { max_attempts: 3, base_delay_secs: 100, max_delay_secs: 500 };
    db.store.fail_job(&job1.id, "err", ts(1), &policy).await.unwrap();
    let next = db.store.claim_next_job(ts(2), 600).await.unwrap().unwrap();
    assert_eq!(next.id, job2.id);
}

#[tokio::test]
async fn settings_admin_sessions_and_feed_tokens() {
    let db = db().await;
    db.store.set_setting("config", r#"{"base_url":"http://x"}"#).await.unwrap();
    assert_eq!(db.store.get_setting("config").await.unwrap().as_deref(), Some(r#"{"base_url":"http://x"}"#));
    assert!(db.store.get_setting("missing").await.unwrap().is_none());
    db.store.set_setting("config", "{}").await.unwrap();
    assert_eq!(db.store.get_setting("config").await.unwrap().as_deref(), Some("{}"));

    assert!(db.store.get_admin().await.unwrap().is_none());
    db.store.set_admin("admin", "hash-value").await.unwrap();
    let admin = db.store.get_admin().await.unwrap().unwrap();
    assert_eq!(admin.username, "admin");
    assert_eq!(admin.password_hash, "hash-value");

    db.store
        .create_session(&NewSession {
            token_hash: "session-hash".to_string(),
            username: "admin".to_string(),
            expires_at: ts(100),
            created_at: ts(0),
        })
        .await
        .unwrap();
    assert_eq!(db.store.get_session_username("session-hash", ts(50)).await.unwrap().as_deref(), Some("admin"));
    assert!(db.store.get_session_username("session-hash", ts(100)).await.unwrap().is_none());
    db.store.delete_session("session-hash").await.unwrap();
    assert!(db.store.get_session_username("session-hash", ts(50)).await.unwrap().is_none());

    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let token_id = db
        .store
        .create_feed_token(&NewFeedToken {
            feed_id: Some(feed.id),
            token_hash: "feed-hash".to_string(),
            label: Some("laptop".to_string()),
            created_at: ts(0),
        })
        .await
        .unwrap();
    let resolved = db.store.verify_feed_token("feed-hash", ts(5)).await.unwrap().unwrap();
    assert_eq!(resolved.id, token_id);
    assert_eq!(resolved.feed_id, Some(feed.id));
    assert_eq!(resolved.last_used_at, Some(ts(5)));
    assert!(db.store.verify_feed_token("other", ts(5)).await.unwrap().is_none());
    assert!(db.store.revoke_feed_token(token_id, ts(6)).await.unwrap());
    assert!(db.store.verify_feed_token("feed-hash", ts(7)).await.unwrap().is_none());
}

#[tokio::test]
async fn stale_running_job_past_lease_is_reclaimed() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep = db.store.insert_episode(feed.id, "u1", &episode("g1", 1), true).await.unwrap();
    let job = db.store.enqueue_job(ep.id, 3, ts(0)).await.unwrap();
    let first = db.store.claim_next_job(ts(0), 10).await.unwrap().unwrap();
    assert_eq!(first.id, job.id);
    assert!(db.store.claim_next_job(ts(10), 10).await.unwrap().is_some());
}

#[tokio::test]
async fn deleting_feed_cascades_to_episodes_and_jobs() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://a/rss"), ts(0)).await.unwrap();
    let ep = db.store.insert_episode(feed.id, "u1", &episode("g1", 1), true).await.unwrap();
    let job = db.store.enqueue_job(ep.id, 3, ts(0)).await.unwrap();
    db.store.delete_feed(feed.id).await.unwrap();
    assert!(db.store.get_episode(ep.id).await.unwrap().is_none());
    assert!(db.store.get_job(&job.id).await.unwrap().is_none());
}

#[tokio::test]
async fn missing_rows_return_none_and_empty_lists() {
    let db = db().await;
    assert!(db.store.get_feed(1).await.unwrap().is_none());
    assert!(db.store.get_feed_by_uuid("nope").await.unwrap().is_none());
    assert!(db.store.get_episode(1).await.unwrap().is_none());
    assert!(db.store.get_episode_by_uuid("nope").await.unwrap().is_none());
    assert!(db.store.get_job("nope").await.unwrap().is_none());
    assert!(db.store.list_jobs(10).await.unwrap().is_empty());
    assert!(db.store.list_episodes(1).await.unwrap().is_empty());
}

#[tokio::test]
async fn oidc_flow_is_single_use_and_expires() {
    let db = db().await;
    let flow = bloopfeed_store::NewOidcFlow {
        state: "state-1".to_string(),
        nonce: "nonce-1".to_string(),
        pkce_verifier: "verifier-1".to_string(),
        redirect_to: Some("/feeds/1".to_string()),
        created_at: ts(0),
        expires_at: ts(600),
    };
    db.store.create_oidc_flow(&flow).await.unwrap();

    let taken = db.store.take_oidc_flow("state-1", ts(30)).await.unwrap().unwrap();
    assert_eq!(taken.state, "state-1");
    assert_eq!(taken.nonce, "nonce-1");
    assert_eq!(taken.pkce_verifier, "verifier-1");
    assert_eq!(taken.redirect_to.as_deref(), Some("/feeds/1"));
    assert_eq!(taken.created_at, ts(0));
    assert_eq!(taken.expires_at, ts(600));

    assert!(db.store.take_oidc_flow("state-1", ts(31)).await.unwrap().is_none());

    let expired = bloopfeed_store::NewOidcFlow {
        state: "state-expired".to_string(),
        nonce: "nonce-2".to_string(),
        pkce_verifier: "verifier-2".to_string(),
        redirect_to: None,
        created_at: ts(0),
        expires_at: ts(10),
    };
    db.store.create_oidc_flow(&expired).await.unwrap();
    assert!(db.store.take_oidc_flow("state-expired", ts(10)).await.unwrap().is_none());
    assert!(db.store.take_oidc_flow("state-expired", ts(5)).await.unwrap().is_none());
}

fn catalog_podcast(id: &str, title: &str, author: &str, category: &str) -> CatalogPodcast {
    CatalogPodcast {
        id: id.to_string(),
        title: title.to_string(),
        author: author.to_string(),
        category: Some(category.to_string()),
        episode_count: Some(10),
        image_url: Some(format!("https://img/{id}.jpg")),
        feed_url: format!("https://feeds/{id}"),
    }
}

#[tokio::test]
async fn catalog_cache_records_searches_and_text_searches_cached_podcasts() {
    let db = db().await;
    let shows = vec![
        catalog_podcast("1", "Hard Fork", "The New York Times", "Technology"),
        catalog_podcast("2", "The Daily", "The New York Times", "News"),
        catalog_podcast("3", "Planet Money", "NPR", "Economics"),
    ];
    db.store
        .record_catalog_search("hard fork", &shows, ts(100))
        .await
        .unwrap();
    assert_eq!(
        db.store.catalog_search_fetched_at("hard fork").await.unwrap(),
        Some(ts(100))
    );

    let ordered = db
        .store
        .list_cached_catalog_search("hard fork", 10)
        .await
        .unwrap();
    assert_eq!(ordered.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["1", "2", "3"]);

    let title_match = db.store.search_cached_catalog("hard", 10).await.unwrap();
    assert_eq!(title_match.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["1"]);

    let author_match = db.store.search_cached_catalog("new york", 10).await.unwrap();
    assert_eq!(author_match.len(), 2);
    assert!(author_match.iter().all(|p| p.author == "The New York Times"));

    let category_match = db.store.search_cached_catalog("econ", 10).await.unwrap();
    assert_eq!(category_match.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["3"]);

    assert!(db.store.search_cached_catalog("   ", 10).await.unwrap().is_empty());

    // Re-recording replaces the stored order and refreshes the timestamp.
    db.store
        .record_catalog_search("hard fork", &shows[..1], ts(200))
        .await
        .unwrap();
    let refreshed = db
        .store
        .list_cached_catalog_search("hard fork", 10)
        .await
        .unwrap();
    assert_eq!(refreshed.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["1"]);
    assert_eq!(
        db.store.catalog_search_fetched_at("hard fork").await.unwrap(),
        Some(ts(200))
    );
}

#[tokio::test]
async fn job_stage_progress_and_skipped_stages_round_trip() {
    let db = db().await;
    let feed = db.store.insert_feed(&new_feed("https://stage/rss"), ts(0)).await.unwrap();
    let ep = db.store.insert_episode(feed.id, "stage-ep", &episode("stage-g", 1), false).await.unwrap();
    let job = db.store.enqueue_job(ep.id, 3, ts(0)).await.unwrap();
    db.store
        .update_job_stage(&job.id, 68.0, "detect", 50.0, &["transcribe".to_string()], ts(5))
        .await
        .unwrap();
    let stored = db.store.get_job(&job.id).await.unwrap().unwrap();
    assert_eq!(stored.progress, 68.0);
    assert_eq!(stored.stage_progress, 50.0);
    assert_eq!(stored.step.as_deref(), Some("detect"));
    assert_eq!(stored.skipped_stages, vec!["transcribe".to_string()]);
    assert_eq!(stored.updated_at, ts(5));
}
