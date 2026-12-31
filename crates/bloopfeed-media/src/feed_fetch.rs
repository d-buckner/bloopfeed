use std::time::Duration;

use bloopfeed_core::rss::{parse_feed, ParsedFeed};
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};

use crate::MediaError;

#[derive(Debug, Clone)]
pub struct FetchedFeed {
    pub not_modified: bool,
    pub feed: Option<ParsedFeed>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

pub struct ReqwestFeedFetcher {
    client: reqwest::Client,
}

impl ReqwestFeedFetcher {
    pub fn new(timeout_secs: u64) -> Result<Self, MediaError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs))
            .build()
            .map_err(|e| MediaError::Http(e.to_string()))?;
        Ok(Self { client })
    }

    pub async fn fetch(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<FetchedFeed, MediaError> {
        let mut request = self.client.get(url);
        if let Some(etag) = etag {
            request = request.header(IF_NONE_MATCH, etag);
        }
        if let Some(last_modified) = last_modified {
            request = request.header(IF_MODIFIED_SINCE, last_modified);
        }

        let response = request
            .send()
            .await
            .map_err(|e| MediaError::Http(e.to_string()))?;
        let status = response.status();
        if status == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(FetchedFeed {
                not_modified: true,
                feed: None,
                etag: None,
                last_modified: None,
            });
        }
        if !status.is_success() {
            return Err(MediaError::Status(format!(
                "upstream feed returned {status}"
            )));
        }

        let etag = response
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let last_modified = response
            .headers()
            .get(LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = response
            .bytes()
            .await
            .map_err(|e| MediaError::Http(e.to_string()))?;
        let feed = parse_feed(&bytes).map_err(|e| MediaError::Parse(e.to_string()))?;

        Ok(FetchedFeed {
            not_modified: false,
            feed: Some(feed),
            etag,
            last_modified,
        })
    }
}
