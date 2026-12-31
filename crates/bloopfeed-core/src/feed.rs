use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeStatus {
    Idle,
    Queued,
    Processing,
    Ready,
    Failed,
}

impl EpisodeStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            EpisodeStatus::Idle => "idle",
            EpisodeStatus::Queued => "queued",
            EpisodeStatus::Processing => "processing",
            EpisodeStatus::Ready => "ready",
            EpisodeStatus::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "idle" => Some(EpisodeStatus::Idle),
            "queued" => Some(EpisodeStatus::Queued),
            "processing" => Some(EpisodeStatus::Processing),
            "ready" => Some(EpisodeStatus::Ready),
            "failed" => Some(EpisodeStatus::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EpisodeInput {
    pub guid: String,
    pub download_url: String,
    pub title: String,
    pub description: Option<String>,
    pub release_date: Option<DateTime<Utc>>,
    pub duration_secs: Option<f64>,
    pub image_url: Option<String>,
    pub season: Option<u32>,
    pub episode_number: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExistingEpisode {
    pub id: i64,
    pub uuid: String,
    pub guid: String,
    pub download_url: String,
    pub title: String,
    pub description: Option<String>,
    pub release_date: Option<DateTime<Utc>>,
    pub duration_secs: Option<f64>,
    pub image_url: Option<String>,
    pub season: Option<u32>,
    pub episode_number: Option<u32>,
    pub has_processed_audio: bool,
    pub status: EpisodeStatus,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeedMeta {
    pub title: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub image_url: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SyncPolicy {
    pub auto_clean_new: bool,
    pub title_excludes: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NewEpisode {
    pub episode: EpisodeInput,
    pub clean: bool,
}

/// How many past episodes to clean when a feed is added.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Backfill {
    #[default]
    None,
    Latest(usize),
    All,
}

impl Backfill {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim().to_ascii_lowercase();
        if trimmed.is_empty() || trimmed == "0" || trimmed == "none" {
            return Ok(Self::None);
        }
        if trimmed == "all" {
            return Ok(Self::All);
        }
        let count: usize = trimmed
            .parse()
            .map_err(|_| format!("invalid backfill value: {raw:?}; use a number or \"all\""))?;
        Ok(if count == 0 { Self::None } else { Self::Latest(count) })
    }
}

impl<'de> Deserialize<'de> for Backfill {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Count(u64),
            Text(String),
        }
        match Option::<Raw>::deserialize(deserializer)? {
            None => Ok(Self::None),
            Some(Raw::Count(0)) => Ok(Self::None),
            Some(Raw::Count(count)) => usize::try_from(count)
                .map(Self::Latest)
                .map_err(serde::de::Error::custom),
            Some(Raw::Text(text)) => Self::parse(&text).map_err(serde::de::Error::custom),
        }
    }
}

/// Picks episode ids to clean now. The caller passes episodes newest first.
/// Skips title-excluded episodes, episodes with clean audio, and episodes
/// that already have an active job.
pub fn select_backfill(
    episodes: &[ExistingEpisode],
    backfill: Backfill,
    title_excludes: &str,
) -> Vec<i64> {
    let eligible = episodes.iter().filter(|episode| {
        !is_title_excluded(title_excludes, &episode.title)
            && !episode.has_processed_audio
            && !matches!(episode.status, EpisodeStatus::Queued | EpisodeStatus::Processing)
    });
    match backfill {
        Backfill::None => Vec::new(),
        Backfill::All => eligible.map(|episode| episode.id).collect(),
        Backfill::Latest(count) => eligible.take(count).map(|episode| episode.id).collect(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EpisodeUpdate {
    pub existing_id: i64,
    pub episode: EpisodeInput,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FeedSyncPlan {
    pub feed_changed: bool,
    pub new_episodes: Vec<NewEpisode>,
    pub updated_episodes: Vec<EpisodeUpdate>,
}

impl FeedSyncPlan {
    pub fn changed(&self) -> bool {
        self.feed_changed || !self.new_episodes.is_empty() || !self.updated_episodes.is_empty()
    }
}

pub fn is_title_excluded(patterns: &str, title: &str) -> bool {
    let phrases = parse_exclude_strings(patterns);
    if phrases.is_empty() || title.is_empty() {
        return false;
    }
    let folded = title.trim().casefold();
    phrases
        .iter()
        .any(|phrase| phrase_matches(phrase, &folded))
}

fn parse_exclude_strings(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|part| part.trim().to_lowercase())
        .filter(|part| !part.is_empty())
        .collect()
}

pub fn normalize_exclude_patterns(value: &str) -> Option<String> {
    let parts: Vec<&str> = value
        .split(',')
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(","))
    }
}

fn phrase_matches(phrase: &str, folded_title: &str) -> bool {
    if phrase.contains('*') {
        wildcard_match(phrase, folded_title)
    } else {
        folded_title.contains(phrase)
    }
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(star_pos) = star {
            pi = star_pos + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

trait CaseFold {
    fn casefold(&self) -> String;
}

impl CaseFold for str {
    fn casefold(&self) -> String {
        self.to_lowercase()
    }
}

pub fn plan_feed_sync(
    existing_feed: Option<&FeedMeta>,
    incoming_feed: &FeedMeta,
    existing_episodes: &[ExistingEpisode],
    incoming_episodes: &[EpisodeInput],
    policy: &SyncPolicy,
) -> FeedSyncPlan {
    let is_add = existing_feed.is_none();
    let feed_changed = existing_feed != Some(incoming_feed);

    let by_guid: HashMap<&str, usize> = existing_episodes
        .iter()
        .enumerate()
        .map(|(idx, ep)| (ep.guid.as_str(), idx))
        .collect();
    let by_url: HashMap<&str, usize> = existing_episodes
        .iter()
        .enumerate()
        .map(|(idx, ep)| (ep.download_url.as_str(), idx))
        .collect();

    let newest_existing_date = existing_episodes
        .iter()
        .filter_map(|ep| ep.release_date)
        .max();

    let mut matched_existing: Vec<bool> = vec![false; existing_episodes.len()];
    let mut new_candidates: Vec<(usize, EpisodeInput)> = Vec::new();
    let mut updated_episodes = Vec::new();

    for (incoming_idx, incoming) in incoming_episodes.iter().enumerate() {
        let found = by_guid
            .get(incoming.guid.as_str())
            .copied()
            .or_else(|| by_url.get(incoming.download_url.as_str()).copied());
        match found {
            Some(existing_idx) => {
                matched_existing[existing_idx] = true;
                let existing = &existing_episodes[existing_idx];
                if episode_changed(existing, incoming) {
                    updated_episodes.push(EpisodeUpdate {
                        existing_id: existing.id,
                        episode: incoming.clone(),
                    });
                }
            }
            None => new_candidates.push((incoming_idx, incoming.clone())),
        }
    }

    let mut clean_flags: Vec<bool> = vec![false; new_candidates.len()];
    if !is_add && policy.auto_clean_new {
        for (idx, (_, ep)) in new_candidates.iter().enumerate() {
            if is_title_excluded(&policy.title_excludes, &ep.title) {
                continue;
            }
            let recent_enough = match newest_existing_date {
                Some(floor) => ep.release_date.is_some_and(|date| date >= floor),
                None => true,
            };
            if recent_enough {
                clean_flags[idx] = true;
            }
        }
    }

    let new_episodes = new_candidates
        .into_iter()
        .zip(clean_flags)
        .map(|((_, episode), clean)| NewEpisode { episode, clean })
        .collect();

    FeedSyncPlan {
        feed_changed,
        new_episodes,
        updated_episodes,
    }
}

fn episode_changed(existing: &ExistingEpisode, incoming: &EpisodeInput) -> bool {
    if existing.guid != incoming.guid
        || existing.download_url != incoming.download_url
        || existing.title != incoming.title
        || existing.description != incoming.description
        || existing.release_date != incoming.release_date
        || existing.image_url != incoming.image_url
        || existing.season != incoming.season
        || existing.episode_number != incoming.episode_number
    {
        return true;
    }
    !existing.has_processed_audio
        && incoming.duration_secs.is_some()
        && existing.duration_secs != incoming.duration_secs
}
