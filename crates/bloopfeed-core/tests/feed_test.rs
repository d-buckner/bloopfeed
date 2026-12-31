use chrono::{TimeZone, Utc};
use bloopfeed_core::feed::{
    is_title_excluded, normalize_exclude_patterns, plan_feed_sync, select_backfill, Backfill,
    EpisodeInput, EpisodeStatus, EpisodeUpdate, ExistingEpisode, FeedMeta, FeedSyncPlan,
    SyncPolicy,
};

fn dt(day: u32) -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2024, 1, day, 12, 0, 0).unwrap()
}

fn meta(title: &str) -> FeedMeta {
    FeedMeta {
        title: title.to_string(),
        description: Some("desc".to_string()),
        author: Some("author".to_string()),
        image_url: Some("https://img/logo.png".to_string()),
        language: Some("en".to_string()),
    }
}

fn input(guid: &str, title: &str, day: Option<u32>) -> EpisodeInput {
    EpisodeInput {
        guid: guid.to_string(),
        download_url: format!("https://audio/{guid}.mp3"),
        title: title.to_string(),
        description: Some(format!("desc {guid}")),
        release_date: day.map(dt),
        duration_secs: Some(100.0),
        image_url: Some("https://img/ep.png".to_string()),
        season: None,
        episode_number: None,
    }
}

fn existing(guid: &str, title: &str, day: Option<u32>) -> ExistingEpisode {
    ExistingEpisode {
        id: 7,
        uuid: "uuid-7".to_string(),
        guid: guid.to_string(),
        download_url: format!("https://audio/{guid}.mp3"),
        title: title.to_string(),
        description: Some(format!("desc {guid}")),
        release_date: day.map(dt),
        duration_secs: Some(100.0),
        image_url: Some("https://img/ep.png".to_string()),
        season: None,
        episode_number: None,
        has_processed_audio: false,
        status: EpisodeStatus::Idle,
    }
}

fn policy() -> SyncPolicy {
    SyncPolicy {
        auto_clean_new: true,
        title_excludes: String::new(),
    }
}

#[test]
fn title_exclude_plain_substring_is_case_insensitive() {
    assert!(is_title_excluded("Trailer, bonus", "A TRAILER episode"));
    assert!(!is_title_excluded("trailer", "regular show"));
    assert!(!is_title_excluded("", "trailer"));
}

#[test]
fn title_exclude_wildcards_match_whole_title() {
    assert!(is_title_excluded("trailer*", "Trailer: live show"));
    assert!(!is_title_excluded("trailer*", "my trailer show"));
    assert!(is_title_excluded("*rerun", "best of rerun"));
    assert!(is_title_excluded("*best*of*", "the best bits of the show"));
    assert!(!is_title_excluded("trailer?", "trailerX"));
}

#[test]
fn normalize_exclude_patterns_trims_and_clears_blank() {
    assert_eq!(
        normalize_exclude_patterns(" trailer , , bonus "),
        Some("trailer,bonus".to_string())
    );
    assert_eq!(normalize_exclude_patterns("  , "), None);
}

fn existing_many() -> Vec<ExistingEpisode> {
    vec![
        ExistingEpisode { id: 3, guid: "g3".into(), title: "newest".into(), ..existing("g3", "newest", Some(3)) },
        ExistingEpisode { id: 2, guid: "g2".into(), title: "Trailer: bonus".into(), ..existing("g2", "Trailer: bonus", Some(2)) },
        ExistingEpisode { id: 1, guid: "g1".into(), title: "old".into(), ..existing("g1", "old", Some(1)) },
    ]
}

#[test]
fn backfill_parses_numbers_all_and_none() {
    assert_eq!(Backfill::parse("0").unwrap(), Backfill::None);
    assert_eq!(Backfill::parse("").unwrap(), Backfill::None);
    assert_eq!(Backfill::parse("10").unwrap(), Backfill::Latest(10));
    assert_eq!(Backfill::parse("ALL").unwrap(), Backfill::All);
    assert!(Backfill::parse("many").is_err());
}

#[test]
fn backfill_selects_newest_eligible_episodes() {
    assert_eq!(select_backfill(&existing_many(), Backfill::None, ""), Vec::<i64>::new());
    assert_eq!(select_backfill(&existing_many(), Backfill::All, "trailer*"), vec![3, 1]);
    assert_eq!(select_backfill(&existing_many(), Backfill::Latest(1), "trailer*"), vec![3]);
    assert_eq!(select_backfill(&existing_many(), Backfill::Latest(2), "trailer*"), vec![3, 1]);
}

#[test]
fn backfill_skips_cleaned_and_active_episodes() {
    let mut episodes = existing_many();
    episodes[0].has_processed_audio = true;
    episodes[1].status = EpisodeStatus::Queued;
    assert_eq!(select_backfill(&episodes, Backfill::All, "trailer*"), vec![1]);
}

#[test]
fn add_feed_plan_leaves_cleaning_to_backfill() {
    let incoming = vec![
        input("g1", "old", Some(1)),
        input("g3", "newest", Some(3)),
    ];
    let plan = plan_feed_sync(None, &meta("Show"), &[], &incoming, &policy());
    assert!(plan.feed_changed);
    assert!(plan.updated_episodes.is_empty());
    assert!(plan.new_episodes.iter().all(|e| !e.clean));
}

#[test]
fn refresh_keeps_unchanged_feed() {
    let feed = meta("Show");
    let existing = vec![existing("g1", "one", Some(1))];
    let incoming = vec![input("g1", "one", Some(1))];
    let plan = plan_feed_sync(Some(&feed), &feed, &existing, &incoming, &policy());
    assert!(!plan.changed());
    assert!(plan.new_episodes.is_empty());
    assert!(plan.updated_episodes.is_empty());
}

#[test]
fn refresh_updates_changed_feed_fields() {
    let old_feed = meta("Show");
    let mut new_feed = meta("Show");
    new_feed.title = "Renamed".to_string();
    let plan = plan_feed_sync(Some(&old_feed), &new_feed, &[], &[], &policy());
    assert!(plan.feed_changed);
    assert!(plan.changed());
}

#[test]
fn refresh_auto_cleans_new_episode_at_or_after_newest_date() {
    let feed = meta("Show");
    let existing = vec![existing("g1", "one", Some(5))];
    let incoming = vec![
        input("g1", "one", Some(5)),
        input("g2", "new", Some(6)),
        input("g0", "back catalog", Some(4)),
    ];
    let plan = plan_feed_sync(Some(&feed), &feed, &existing, &incoming, &policy());
    let by_guid: std::collections::HashMap<_, _> = plan
        .new_episodes
        .iter()
        .map(|n| (n.episode.guid.as_str(), n.clean))
        .collect();
    assert_eq!(by_guid.get("g2"), Some(&true));
    assert_eq!(by_guid.get("g0"), Some(&false));
}

#[test]
fn refresh_respects_auto_clean_off_and_title_excludes() {
    let feed = meta("Show");
    let existing = vec![existing("g1", "one", Some(1))];
    let incoming = vec![
        input("g1", "one", Some(1)),
        input("g2", "new", Some(2)),
        input("g3", "Trailer: x", Some(3)),
    ];
    let mut p = policy();
    p.auto_clean_new = false;
    p.title_excludes = "trailer*".to_string();
    let plan = plan_feed_sync(Some(&feed), &feed, &existing, &incoming, &p);
    assert!(plan.new_episodes.iter().all(|n| !n.clean));

    let mut p = policy();
    p.title_excludes = "trailer*".to_string();
    let plan = plan_feed_sync(Some(&feed), &feed, &existing, &incoming, &p);
    let by_guid: std::collections::HashMap<_, _> = plan
        .new_episodes
        .iter()
        .map(|n| (n.episode.guid.as_str(), n.clean))
        .collect();
    assert_eq!(by_guid.get("g2"), Some(&true));
    assert_eq!(by_guid.get("g3"), Some(&false));
}

#[test]
fn refresh_updates_episode_season_and_number() {
    let feed = meta("Show");
    let old = existing("g1", "one", Some(1));
    let mut new_ep = input("g1", "one", Some(1));
    new_ep.season = Some(2);
    new_ep.episode_number = Some(9);
    let plan = plan_feed_sync(Some(&feed), &feed, &[old], &[new_ep.clone()], &policy());
    assert_eq!(plan.updated_episodes.len(), 1);
    assert_eq!(plan.updated_episodes[0].episode.season, Some(2));
    assert_eq!(plan.updated_episodes[0].episode.episode_number, Some(9));
}

#[test]
fn refresh_updates_changed_episode_fields() {
    let feed = meta("Show");
    let old = existing("g1", "old title", Some(1));
    let mut new_ep = input("g1", "new title", Some(1));
    new_ep.description = Some("new desc".to_string());
    let plan = plan_feed_sync(Some(&feed), &feed, &[old], &[new_ep.clone()], &policy());
    assert_eq!(
        plan.updated_episodes,
        vec![EpisodeUpdate {
            existing_id: 7,
            episode: new_ep,
        }]
    );
}

#[test]
fn refresh_heals_guid_changed_but_same_download_url() {
    let feed = meta("Show");
    let old = existing("old-guid", "title", Some(1));
    let mut new_ep = input("new-guid", "title", Some(1));
    new_ep.download_url = old.download_url.clone();
    let plan = plan_feed_sync(Some(&feed), &feed, &[old], &[new_ep.clone()], &policy());
    assert!(plan.new_episodes.is_empty());
    assert_eq!(plan.updated_episodes.len(), 1);
    assert_eq!(plan.updated_episodes[0].existing_id, 7);
    assert_eq!(plan.updated_episodes[0].episode.guid, "new-guid");
}

#[test]
fn refresh_does_not_overwrite_duration_after_processing() {
    let feed = meta("Show");
    let mut old = existing("g1", "one", Some(1));
    old.has_processed_audio = true;
    let mut new_ep = input("g1", "one", Some(1));
    new_ep.duration_secs = Some(55.0);
    let plan = plan_feed_sync(Some(&feed), &feed, &[old], &[new_ep], &policy());
    assert!(plan.updated_episodes.is_empty());
}

#[test]
fn refresh_matches_episode_without_release_date() {
    let feed = meta("Show");
    let old = existing("g1", "one", Some(1));
    let incoming = vec![input("g1", "one", Some(1)), input("g2", "undated", None)];
    let plan = plan_feed_sync(Some(&feed), &feed, &[old], &incoming, &policy());
    let new = plan
        .new_episodes
        .iter()
        .find(|n| n.episode.guid == "g2")
        .unwrap();
    assert!(!new.clean);
}

#[test]
fn plan_changed_is_true_for_new_or_updated_episodes() {
    let feed = meta("Show");
    let existing = vec![existing("g1", "one", Some(1))];
    let incoming = vec![input("g1", "one", Some(1)), input("g2", "two", Some(2))];
    let plan: FeedSyncPlan = plan_feed_sync(Some(&feed), &feed, &existing, &incoming, &policy());
    assert!(plan.changed());
}
