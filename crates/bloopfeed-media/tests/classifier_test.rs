use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use bloopfeed_media::classifier::OpenAiClassifier;
use bloopfeed_media::MediaError;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Captured {
    authorization: Option<String>,
    body: Value,
}

async fn spawn_server(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/v1")
}

fn chat_response(content: &str) -> Json<Value> {
    Json(json!({
        "choices": [{"message": {"role": "assistant", "content": content}}]
    }))
}

#[tokio::test]
async fn sends_chat_completion_request_and_parses_detection() {
    let captured: Arc<Mutex<Option<Captured>>> = Arc::new(Mutex::new(None));
    let slot = captured.clone();
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |headers: HeaderMap, body: Bytes| {
            let slot = slot.clone();
            async move {
                let body: Value = serde_json::from_slice(&body).unwrap();
                *slot.lock().unwrap() = Some(Captured {
                    authorization: headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string),
                    body,
                });
                chat_response(
                    r#"{"ad_segments":[{"segment_offset":12.5,"confidence":0.9}],"content_type":"promotional_external","confidence":0.8}"#,
                )
            }
        }),
    );
    let base = spawn_server(app).await;

    let classifier = OpenAiClassifier::new(
        base,
        Some("secret".to_string()),
        "local-model",
        512,
        30,
    )
    .unwrap();
    let response = classifier
        .classify(0, "system text", "user text")
        .await
        .unwrap();

    assert_eq!(response.ad_segments.len(), 1);
    assert_eq!(response.ad_segments[0].segment_offset, 12.5);
    assert_eq!(response.ad_segments[0].confidence, 0.9);

    let captured = captured.lock().unwrap().clone().unwrap();
    assert_eq!(captured.authorization.as_deref(), Some("Bearer secret"));
    assert_eq!(captured.body["model"], "local-model");
    assert_eq!(captured.body["temperature"].as_f64(), Some(0.0));
    assert_eq!(captured.body["max_tokens"], 512);
    assert!(captured.body.get("response_format").is_none());
    assert_eq!(captured.body["messages"][0]["role"], "system");
    assert_eq!(captured.body["messages"][0]["content"], "system text");
    assert_eq!(captured.body["messages"][1]["role"], "user");
    assert_eq!(captured.body["messages"][1]["content"], "user text");
}

#[tokio::test]
async fn parses_fenced_and_truncated_content_without_auth_header() {
    let captured: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let slot = captured.clone();
    let app = Router::new().route(
        "/v1/chat/completions",
        post(move |headers: HeaderMap| {
            let slot = slot.clone();
            async move {
                *slot.lock().unwrap() = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                chat_response("```json\n{\"ad_segments\":[{\"segment_offset\":5,\"confidence\":0.7}")
            }
        }),
    );
    let base = spawn_server(app).await;

    let classifier =
        OpenAiClassifier::new(base, None, "local-model", 512, 30).unwrap();
    let response = classifier.classify(2, "sys", "user").await.unwrap();

    assert_eq!(response.ad_segments.len(), 1);
    assert_eq!(response.ad_segments[0].segment_offset, 5.0);
    assert_eq!(response.ad_segments[0].confidence, 0.7);
    assert_eq!(*captured.lock().unwrap(), None);
}

#[tokio::test]
async fn http_500_returns_status_error() {
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "model crashed") }),
    );
    let base = spawn_server(app).await;

    let classifier =
        OpenAiClassifier::new(base, None, "local-model", 512, 30).unwrap();
    let err = classifier.classify(1, "sys", "user").await.unwrap_err();
    match err {
        MediaError::Status(msg) => assert!(msg.contains("500"), "unexpected message: {msg}"),
        other => panic!("expected Status error, got {other:?}"),
    }
}

#[tokio::test]
async fn missing_choices_returns_parse_error_with_chunk_index() {
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|| async { Json(json!({"error": "unexpected shape"})) }),
    );
    let base = spawn_server(app).await;

    let classifier =
        OpenAiClassifier::new(base, None, "local-model", 512, 30).unwrap();
    let err = classifier.classify(3, "sys", "user").await.unwrap_err();
    match err {
        MediaError::Parse(msg) => assert!(msg.contains("chunk 3"), "unexpected message: {msg}"),
        other => panic!("expected Parse error, got {other:?}"),
    }
}

#[tokio::test]
async fn empty_content_returns_parse_error() {
    let app = Router::new().route(
        "/v1/chat/completions",
        post(|| async { chat_response("   ") }),
    );
    let base = spawn_server(app).await;

    let classifier =
        OpenAiClassifier::new(base, None, "local-model", 512, 30).unwrap();
    let err = classifier.classify(0, "sys", "user").await.unwrap_err();
    assert!(matches!(err, MediaError::Parse(_)));
}
