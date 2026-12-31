use async_trait::async_trait;

use bloopfeed_core::rss::ParsedFeed;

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