use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use bloopfeed_core::config::TranscribeConfig;
use bloopfeed_media::transcribe::OpenAiTranscriber;
use bloopfeed_media::MediaError;
use serde_json::json;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Captured {
    content_type: Option<String>,
    authorization: Option<String>,
    body: String,
}

async fn spawn_server(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/v1")
}

fn capture(headers: &HeaderMap, body: &Bytes) -> Captured {
    Captured {
        content_type: headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string),
        authorization: headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string),
        body: String::from_utf8_lossy(body).to_string(),
    }
}

fn config(base_url: String) -> TranscribeConfig {
    TranscribeConfig {
        endpoint_id: None,
        base_url,
        api_key: Some("test-key".to_string()),
        model: "whisper-test".to_string(),
        language: Some("en".to_string()),
        timeout_secs: 30,
        chunk_mb: 24,
    }
}

#[tokio::test]
async fn sends_multipart_and_parses_segments() {
    let captured: Arc<Mutex<Option<Captured>>> = Arc::new(Mutex::new(None));
    let slot = captured.clone();
    let app = Router::new().route(
        "/v1/audio/transcriptions",
        post(move |headers: HeaderMap, body: Bytes| {
            let slot = slot.clone();
            async move {
                *slot.lock().unwrap() = Some(capture(&headers, &body));
                Json(json!({
                    "text": "Hello world",
                    "language": "en",
                    "segments": [
                        {"start": 0.0, "end": 1.5, "text": " Hello"},
                        {"start": 1.5, "end": 3.0, "text": " world"}
                    ]
                }))
            }
        }),
    );
    let base = spawn_server(app).await;

    let dir = tempfile::tempdir().unwrap();
    let audio = dir.path().join("sample.mp3");
    tokio::fs::write(&audio, b"fake-mp3-bytes").await.unwrap();

    let transcriber = OpenAiTranscriber::new(30).unwrap();
    let transcript = transcriber.transcribe_file(&audio, &config(base)).await.unwrap();

    assert_eq!(transcript.language.as_deref(), Some("en"));
    assert_eq!(transcript.segments.len(), 2);
    assert_eq!(transcript.segments[0].start, 0.0);
    assert_eq!(transcript.segments[0].end, 1.5);
    assert_eq!(transcript.segments[0].text, " Hello");
    assert_eq!(transcript.segments[1].text, " world");

    let captured = captured.lock().unwrap().clone().unwrap();
    let content_type = captured.content_type.unwrap();
    assert!(content_type.starts_with("multipart/form-data; boundary="));
    assert!(captured.body.contains("name=\"model\""));
    assert!(captured.body.contains("whisper-test"));
    assert!(captured.body.contains("name=\"file\""));
    assert!(captured.body.contains("filename=\"sample.mp3\""));
    assert!(captured.body.contains("fake-mp3-bytes"));
    assert!(captured.body.contains("response_format"));
    assert!(captured.body.contains("verbose_json"));
    assert!(captured.body.contains("timestamp_granularities[]"));
    assert!(captured.body.contains("segment"));
    assert!(captured.body.contains("name=\"language\""));
    assert_eq!(captured.authorization.as_deref(), Some("Bearer test-key"));
}

#[tokio::test]
async fn falls_back_to_text_when_segments_missing() {
    let app = Router::new().route(
        "/v1/audio/transcriptions",
        post(|| async { Json(json!({"text": "only text"})) }),
    );
    let base = spawn_server(app).await;

    let dir = tempfile::tempdir().unwrap();
    let audio = dir.path().join("sample.mp3");
    tokio::fs::write(&audio, b"fake-mp3-bytes").await.unwrap();

    let transcriber = OpenAiTranscriber::default();
    let cfg = TranscribeConfig {
        api_key: None,
        language: None,
        ..config(base)
    };
    let transcript = transcriber.transcribe_file(&audio, &cfg).await.unwrap();

    assert_eq!(transcript.segments.len(), 1);
    assert_eq!(transcript.segments[0].start, 0.0);
    assert_eq!(transcript.segments[0].end, 0.0);
    assert_eq!(transcript.segments[0].text, "only text");
}

#[tokio::test]
async fn unauthorized_returns_status_error_with_body_snippet() {
    let app = Router::new().route(
        "/v1/audio/transcriptions",
        post(|| async { (StatusCode::UNAUTHORIZED, "bad api key") }),
    );
    let base = spawn_server(app).await;

    let dir = tempfile::tempdir().unwrap();
    let audio = dir.path().join("sample.mp3");
    tokio::fs::write(&audio, b"fake-mp3-bytes").await.unwrap();

    let transcriber = OpenAiTranscriber::new(30).unwrap();
    let err = transcriber
        .transcribe_file(&audio, &config(base))
        .await
        .unwrap_err();
    match err {
        MediaError::Status(msg) => {
            assert!(msg.contains("401"), "unexpected message: {msg}");
            assert!(msg.contains("bad api key"), "unexpected message: {msg}");
        }
        other => panic!("expected Status error, got {other:?}"),
    }
}
