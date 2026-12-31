use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::MediaError;
use bloopfeed_core::progress::{PipelineStage, ProgressReporter, StageProgress};

pub async fn download_audio(url: &str, dest: &Path) -> Result<u64, MediaError> {
    download_audio_with_progress(url, dest, None).await
}

pub async fn download_audio_with_progress(
    url: &str,
    dest: &Path,
    progress: Option<&dyn ProgressReporter>,
) -> Result<u64, MediaError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(1800))
        .build()
        .map_err(|e| MediaError::Http(e.to_string()))?;

    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| MediaError::Http(e.to_string()))?;

    let status = response.status();
    if !status.is_success() {
        return Err(MediaError::Status(format!(
            "audio download returned {status}"
        )));
    }

    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| MediaError::Io(format!("could not create download dir: {e}")))?;
    }

    let file_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("download");
    let temp_path: PathBuf = dest.with_file_name(format!(".{file_name}.{}.part", Uuid::new_v4()));

    let result = write_stream(response, &temp_path, progress).await;
    match result {
        Ok(bytes) => {
            tokio::fs::rename(&temp_path, dest)
                .await
                .map_err(|e| MediaError::Io(format!("could not move download into place: {e}")))?;
            if let Some(reporter) = progress {
                reporter
                    .report(StageProgress::new(PipelineStage::Download, 1.0))
                    .await;
            }
            Ok(bytes)
        }
        Err(err) => {
            let _ = tokio::fs::remove_file(&temp_path).await;
            Err(err)
        }
    }
}

async fn write_stream(
    response: reqwest::Response,
    temp_path: &Path,
    progress: Option<&dyn ProgressReporter>,
) -> Result<u64, MediaError> {
    let expected = response.content_length();
    let mut file = tokio::fs::File::create(temp_path)
        .await
        .map_err(|e| MediaError::Io(format!("could not create temp download file: {e}")))?;
    let mut stream = response.bytes_stream();
    let mut total = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| MediaError::Http(e.to_string()))?;
        file.write_all(&chunk)
            .await
            .map_err(|e| MediaError::Io(format!("could not write download: {e}")))?;
        total += chunk.len() as u64;
        if let (Some(reporter), Some(length)) = (progress, expected.filter(|len| *len > 0)) {
            reporter
                .report(StageProgress::new(
                    PipelineStage::Download,
                    total as f64 / length as f64,
                ))
                .await;
        }
    }
    file.flush()
        .await
        .map_err(|e| MediaError::Io(format!("could not flush download: {e}")))?;
    Ok(total)
}
