use axum::http::StatusCode;
use axum::routing::get;
use axum::Router;
use bloopfeed_media::download::download_audio;
use bloopfeed_media::MediaError;

async fn spawn_server(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn downloads_audio_into_created_parent_dir() {
    let base = spawn_server(Router::new().route(
        "/episode.mp3",
        get(|| async { vec![1u8, 2, 3, 4, 5, 6, 7, 8] }),
    ))
    .await;

    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("nested").join("audio").join("source.mp3");

    let bytes = download_audio(&format!("{base}/episode.mp3"), &dest)
        .await
        .unwrap();

    assert_eq!(bytes, 8);
    assert_eq!(tokio::fs::read(&dest).await.unwrap(), vec![1, 2, 3, 4, 5, 6, 7, 8]);
    let leftovers: Vec<_> = std::fs::read_dir(dest.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(leftovers, vec!["source.mp3".to_string()]);
}

#[tokio::test]
async fn rejects_404_with_status_error() {
    let base = spawn_server(Router::new().route(
        "/missing.mp3",
        get(|| async { (StatusCode::NOT_FOUND, "not found") }),
    ))
    .await;

    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("source.mp3");

    let err = download_audio(&format!("{base}/missing.mp3"), &dest)
        .await
        .unwrap_err();
    match err {
        MediaError::Status(msg) => assert!(msg.contains("404"), "unexpected message: {msg}"),
        other => panic!("expected Status error, got {other:?}"),
    }
    assert!(!dest.exists());
}
