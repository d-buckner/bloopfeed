use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Duration;
use bloopfeed_store::Store;
use serde::Deserialize;

use crate::Clock;

const ITUNES_SEARCH_URL: &str = "https://itunes.apple.com/search";
const ITUNES_LOOKUP_URL: &str = "https://itunes.apple.com/lookup";
const TOP_CHART_URL: &str =
    "https://rss.marketingtools.apple.com/api/v2/us/podcasts/top/25/podcasts.json";
const SEARCH_LIMIT: u32 = 24;
pub const CATALOG_CACHE_TTL_SECS: i64 = 3600;

pub use bloopfeed_store::CatalogPodcast;

#[async_trait]
pub trait PodcastCatalog: Send + Sync {
    /// Search by term. An empty query returns the trending list.
    async fn search(&self, query: &str) -> Result<Vec<CatalogPodcast>, String>;
}

pub struct ItunesCatalog {
    client: reqwest::Client,
}

impl ItunesCatalog {
    pub fn new(timeout_secs: u64) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(timeout_secs.max(1)))
            .user_agent("bloopfeed/0.1")
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { client })
    }

    async fn search_term(&self, query: &str) -> Result<Vec<CatalogPodcast>, String> {
        let response = self
            .client
            .get(ITUNES_SEARCH_URL)
            .query(&[
                ("media", "podcast"),
                ("entity", "podcast"),
                ("limit", &SEARCH_LIMIT.to_string()),
                ("term", query),
            ])
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let body = response.text().await.map_err(|e| e.to_string())?;
        parse_search_json(&body)
    }

    async fn trending(&self) -> Result<Vec<CatalogPodcast>, String> {
        let chart = self
            .client
            .get(TOP_CHART_URL)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .text()
            .await
            .map_err(|e| e.to_string())?;
        let items = parse_top_json(&chart)?;
        if items.is_empty() {
            return Ok(Vec::new());
        }
        let ids = items
            .iter()
            .map(|item| item.id.clone())
            .collect::<Vec<_>>()
            .join(",");
        let lookup = self
            .client
            .get(ITUNES_LOOKUP_URL)
            .query(&[("id", ids.as_str()), ("entity", "podcast")])
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .text()
            .await
            .map_err(|e| e.to_string())?;
        merge_trending(items, &lookup)
    }
}

#[async_trait]
impl PodcastCatalog for ItunesCatalog {
    async fn search(&self, query: &str) -> Result<Vec<CatalogPodcast>, String> {
        let term = query.trim();
        if term.is_empty() {
            self.trending().await
        } else {
            self.search_term(term).await
        }
    }
}

#[derive(Debug, Deserialize)]
struct ItunesSearchResponse {
    #[serde(default)]
    results: Vec<ItunesSearchItem>,
}

#[derive(Debug, Deserialize)]
struct ItunesSearchItem {
    #[serde(rename = "collectionId")]
    collection_id: Option<u64>,
    #[serde(rename = "collectionName")]
    collection_name: Option<String>,
    #[serde(rename = "trackName")]
    track_name: Option<String>,
    #[serde(rename = "artistName")]
    artist_name: Option<String>,
    #[serde(rename = "primaryGenreName")]
    primary_genre_name: Option<String>,
    #[serde(rename = "trackCount")]
    track_count: Option<u32>,
    #[serde(rename = "artworkUrl600")]
    artwork_url_600: Option<String>,
    #[serde(rename = "artworkUrl100")]
    artwork_url_100: Option<String>,
    #[serde(rename = "feedUrl")]
    feed_url: Option<String>,
}

fn search_item_to_podcast(item: &ItunesSearchItem) -> Option<CatalogPodcast> {
    let feed_url = item.feed_url.clone()?.trim().to_string();
    if feed_url.is_empty() {
        return None;
    }
    let id = item.collection_id?;
    let title = item
        .collection_name
        .clone()
        .or_else(|| item.track_name.clone())?;
    Some(CatalogPodcast {
        id: id.to_string(),
        title,
        author: item.artist_name.clone().unwrap_or_default(),
        category: item.primary_genre_name.clone(),
        episode_count: item.track_count,
        image_url: item
            .artwork_url_600
            .clone()
            .or_else(|| item.artwork_url_100.clone()),
        feed_url,
    })
}

pub fn parse_search_json(body: &str) -> Result<Vec<CatalogPodcast>, String> {
    let parsed: ItunesSearchResponse =
        serde_json::from_str(body).map_err(|e| format!("invalid catalog response: {e}"))?;
    Ok(parsed
        .results
        .iter()
        .filter_map(search_item_to_podcast)
        .collect())
}

#[derive(Debug, Deserialize)]
struct TopResponse {
    feed: TopFeed,
}

#[derive(Debug, Deserialize)]
struct TopFeed {
    #[serde(default)]
    results: Vec<TopItem>,
}

#[derive(Debug, Deserialize)]
struct TopItem {
    id: String,
    name: String,
    #[serde(rename = "artistName")]
    artist_name: String,
    #[serde(rename = "artworkUrl100")]
    artwork_url_100: Option<String>,
    #[serde(default)]
    genres: Vec<TopGenre>,
}

#[derive(Debug, Deserialize)]
struct TopGenre {
    name: String,
}

fn parse_top_json(body: &str) -> Result<Vec<TopItem>, String> {
    let parsed: TopResponse =
        serde_json::from_str(body).map_err(|e| format!("invalid top chart response: {e}"))?;
    Ok(parsed.feed.results)
}

fn merge_trending(items: Vec<TopItem>, lookup_body: &str) -> Result<Vec<CatalogPodcast>, String> {
    let parsed: ItunesSearchResponse =
        serde_json::from_str(lookup_body).map_err(|e| format!("invalid lookup response: {e}"))?;
    let mut by_id: HashMap<u64, ItunesSearchItem> = HashMap::new();
    for item in parsed.results {
        if let Some(id) = item.collection_id {
            by_id.insert(id, item);
        }
    }
    Ok(items
        .into_iter()
        .filter_map(|item| {
            let lookup = by_id.get(&item.id.parse::<u64>().ok()?)?;
            let feed_url = lookup.feed_url.clone()?.trim().to_string();
            if feed_url.is_empty() {
                return None;
            }
            Some(CatalogPodcast {
                id: item.id,
                title: item.name,
                author: lookup
                    .artist_name
                    .clone()
                    .unwrap_or(item.artist_name),
                category: lookup
                    .primary_genre_name
                    .clone()
                    .or_else(|| item.genres.first().map(|genre| genre.name.clone())),
                episode_count: lookup.track_count,
                image_url: item.artwork_url_100.or_else(|| lookup.artwork_url_100.clone()),
                feed_url,
            })
        })
        .collect())
}

pub struct CachedCatalog {
    inner: Arc<dyn PodcastCatalog>,
    store: Store,
    clock: Arc<dyn Clock>,
    ttl: Duration,
}

impl CachedCatalog {
    pub fn new(
        inner: Arc<dyn PodcastCatalog>,
        store: Store,
        clock: Arc<dyn Clock>,
        ttl: Duration,
    ) -> Self {
        Self {
            inner,
            store,
            clock,
            ttl,
        }
    }

    async fn cached_results(
        &self,
        key: &str,
        limit: u32,
    ) -> Result<Vec<CatalogPodcast>, String> {
        if !key.is_empty() {
            let matches = self
                .store
                .search_cached_catalog(key, limit)
                .await
                .map_err(|e| e.to_string())?;
            if !matches.is_empty() {
                return Ok(matches);
            }
        }
        self.store
            .list_cached_catalog_search(key, limit)
            .await
            .map_err(|e| e.to_string())
    }
}

#[async_trait]
impl PodcastCatalog for CachedCatalog {
    async fn search(&self, query: &str) -> Result<Vec<CatalogPodcast>, String> {
        let key = query.trim().to_lowercase();
        let now = self.clock.now();
        if let Some(fetched_at) = self
            .store
            .catalog_search_fetched_at(&key)
            .await
            .map_err(|e| e.to_string())?
        {
            if now - fetched_at < self.ttl {
                let cached = self.cached_results(&key, SEARCH_LIMIT).await?;
                if !cached.is_empty() {
                    return Ok(cached);
                }
            }
        }
        match self.inner.search(&key).await {
            Ok(items) => {
                self.store
                    .record_catalog_search(&key, &items, now)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(items)
            }
            Err(err) => {
                let cached = self.cached_results(&key, SEARCH_LIMIT).await?;
                if cached.is_empty() {
                    Err(err)
                } else {
                    Ok(cached)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_search_results_and_skips_items_without_feeds() {
        let body = r#"{
            "results": [
                {
                    "collectionId": 1528594034,
                    "collectionName": "Hard Fork",
                    "artistName": "The New York Times",
                    "primaryGenreName": "Technology",
                    "trackCount": 48,
                    "artworkUrl600": "https://img/600.jpg",
                    "artworkUrl100": "https://img/100.jpg",
                    "feedUrl": "https://feeds.simplecast.com/6HKOhNgS"
                },
                { "collectionId": 1, "collectionName": "No Feed" }
            ]
        }"#;
        let result = parse_search_json(body).unwrap();
        assert_eq!(
            result,
            vec![CatalogPodcast {
                id: "1528594034".to_string(),
                title: "Hard Fork".to_string(),
                author: "The New York Times".to_string(),
                category: Some("Technology".to_string()),
                episode_count: Some(48),
                image_url: Some("https://img/600.jpg".to_string()),
                feed_url: "https://feeds.simplecast.com/6HKOhNgS".to_string(),
            }]
        );
    }

    #[test]
    fn merges_top_chart_items_with_lookup_details_in_chart_order() {
        let top = r#"{
            "feed": {
                "results": [
                    {
                        "id": "1322200189",
                        "name": "Crime Junkie",
                        "artistName": "Audiochuck",
                        "artworkUrl100": "https://img/crime.jpg",
                        "genres": [{ "name": "True Crime" }]
                    },
                    {
                        "id": "1200361736",
                        "name": "The Daily",
                        "artistName": "The New York Times",
                        "artworkUrl100": "https://img/daily.jpg",
                        "genres": [{ "name": "News" }]
                    }
                ]
            }
        }"#;
        let lookup = r#"{
            "results": [
                {
                    "collectionId": 1200361736,
                    "collectionName": "The Daily",
                    "artistName": "The New York Times",
                    "primaryGenreName": "News",
                    "trackCount": 2826,
                    "feedUrl": "https://feeds.simplecast.com/Sl5CSM3S"
                },
                {
                    "collectionId": 1322200189,
                    "collectionName": "Crime Junkie",
                    "artistName": "Audiochuck",
                    "primaryGenreName": "True Crime",
                    "trackCount": 542,
                    "artworkUrl600": "https://img/crime600.jpg",
                    "feedUrl": "https://feeds.simplecast.com/qm_9xx0g"
                }
            ]
        }"#;
        let items = parse_top_json(top).unwrap();
        let merged = merge_trending(items, lookup).unwrap();
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].title, "Crime Junkie");
        assert_eq!(merged[0].feed_url, "https://feeds.simplecast.com/qm_9xx0g");
        assert_eq!(merged[0].episode_count, Some(542));
        assert_eq!(merged[1].title, "The Daily");
        assert_eq!(merged[1].image_url.as_deref(), Some("https://img/daily.jpg"));
    }
}
