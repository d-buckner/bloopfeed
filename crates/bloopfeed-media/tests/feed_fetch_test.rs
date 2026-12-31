use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use bloopfeed_media::feed_fetch::ReqwestFeedFetcher;
use bloopfeed_media::MediaError;
use std::sync::{Arc, Mutex};

const RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0">
<channel>
<title>Test Podcast</title>
<description>A test feed</description>
<language>en</language>
<item>
<title>Episode 1</title>
<guid>ep-1</guid>
<enclosure url="https://example.com/ep1.mp3" length="1234" type="audio/mpeg"/>
<description>First episode</description>
<pubDate>Wed, 21 Oct 2015 07:28:00 GMT</pubDate>
</item>
</channel>
</rss>"#;

#[derive(Clone, Default)]
struct CapturedHeaders {
    if_none_match: Option<String>,
    if_modified_since: Option<String>,
}

async fn spawn_server(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn fetches_and_parses_feed_with_headers() {
    let captured: Arc<Mutex<Option<CapturedHeaders>>> = Arc::new(Mutex::new(None));
    let slot = captured.clone();
    let app = Router::new().route(
        "/feed.xml",
        get(move |headers: HeaderMap| {
            let slot = slot.clone();
            async move {
                *slot.lock().unwrap() = Some(CapturedHeaders {
                    if_none_match: header(&headers, "if-none-match"),
                    if_modified_since: header(&headers, "if-modified-since"),
                });
                let mut response = RSS.into_response();
                response
                    .headers_mut()
                    .insert("etag", HeaderValue::from_static("\"abc123\""));
                response.headers_mut().insert(
                    "last-modified",
                    HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT"),
                );
                response
            }
        }),
    );
    let base = spawn_server(app).await;

    let fetcher = ReqwestFeedFetcher::new(30).unwrap();
    let fetched = fetcher
        .fetch(
            &format!("{base}/feed.xml"),
            Some("\"old\""),
            Some("Tue, 20 Oct 2015 07:28:00 GMT"),
        )
        .await
        .unwrap();

    assert!(!fetched.not_modified);
    let feed = fetched.feed.unwrap();
    assert_eq!(feed.title, "Test Podcast");
    assert_eq!(feed.episodes.len(), 1);
    assert_eq!(feed.episodes[0].download_url, "https://example.com/ep1.mp3");
    assert_eq!(fetched.etag.as_deref(), Some("\"abc123\""));
    assert_eq!(
        fetched.last_modified.as_deref(),
        Some("Wed, 21 Oct 2015 07:28:00 GMT")
    );

    let captured = captured.lock().unwrap().clone().unwrap();
    assert_eq!(captured.if_none_match.as_deref(), Some("\"old\""));
    assert_eq!(
        captured.if_modified_since.as_deref(),
        Some("Tue, 20 Oct 2015 07:28:00 GMT")
    );
}

#[tokio::test]
async fn not_modified_returns_empty_feed() {
    let app = Router::new().route(
        "/feed.xml",
        get(|| async { StatusCode::NOT_MODIFIED }),
    );
    let base = spawn_server(app).await;

    let fetcher = ReqwestFeedFetcher::new(30).unwrap();
    let fetched = fetcher.fetch(&format!("{base}/feed.xml"), None, None).await.unwrap();

    assert!(fetched.not_modified);
    assert!(fetched.feed.is_none());
    assert!(fetched.etag.is_none());
    assert!(fetched.last_modified.is_none());
}

#[tokio::test]
async fn server_error_returns_status_error() {
    let app = Router::new().route(
        "/feed.xml",
        get(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "boom") }),
    );
    let base = spawn_server(app).await;

    let fetcher = ReqwestFeedFetcher::new(30).unwrap();
    let err = fetcher.fetch(&format!("{base}/feed.xml"), None, None).await.unwrap_err();
    match err {
        MediaError::Status(msg) => assert!(msg.contains("500"), "unexpected message: {msg}"),
        other => panic!("expected Status error, got {other:?}"),
    }
}

fn header(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}
