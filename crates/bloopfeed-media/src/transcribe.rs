use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use bloopfeed_core::config::TranscribeConfig;
use bloopfeed_core::transcript::{Transcript, TranscriptSegment};
use serde::Deserialize;

use crate::MediaError;
use bloopfeed_core::progress::{PipelineStage, ProgressReporter, StageProgress};
use tokio::process::Command;
use uuid::Uuid;

pub struct OpenAiTranscriber {
    client: reqwest::Client,
}

impl OpenAiTranscriber {
    pub fn new(timeout_secs: u64) -> Result<Self, MediaError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs))
            .build()
            .map_err(|e| MediaError::Http(e.to_string()))?;
        Ok(Self { client })
    }

    pub async fn transcribe_file(
        &self,
        path: &Path,
        config: &TranscribeConfig,
    ) -> Result<Transcript, MediaError> {
        self.transcribe_file_with_progress(path, config, None).await
    }

    pub async fn transcribe_file_with_progress(
        &self,
        path: &Path,
        config: &TranscribeConfig,
        progress: Option<&dyn ProgressReporter>,
    ) -> Result<Transcript, MediaError> {
        let file_size = tokio::fs::metadata(path)
            .await
            .map_err(|e| MediaError::Io(format!("could not read audio metadata: {e}")))?
            .len();
        let chunk_bytes = (config.chunk_mb as u64).saturating_mul(1024 * 1024);
        if chunk_bytes == 0 || file_size <= chunk_bytes {
            let transcript = self.transcribe_single(path, config).await?;
            if let Some(reporter) = progress {
                reporter
                    .report(StageProgress::new(PipelineStage::Transcribe, 1.0))
                    .await;
            }
            return Ok(transcript);
        }
        let duration_secs = match crate::ffmpeg::probe_duration_secs(path).await {
            Ok(value) if value > 0.0 => value,
            _ => {
                let transcript = self.transcribe_single(path, config).await?;
                if let Some(reporter) = progress {
                    reporter
                        .report(StageProgress::new(PipelineStage::Transcribe, 1.0))
                        .await;
                }
                return Ok(transcript);
            }
        };
        let part_count = file_size.div_ceil(chunk_bytes).max(1) as usize;
        let segment_secs = duration_secs / part_count as f64;
        let temp_dir = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!(".transcribe-{}", Uuid::new_v4()));
        let parts = match split_audio(path, &temp_dir, segment_secs).await {
            Ok(parts) if parts.len() > 1 => parts,
            _ => {
                let _ = tokio::fs::remove_dir_all(&temp_dir).await;
                let transcript = self.transcribe_single(path, config).await?;
                if let Some(reporter) = progress {
                    reporter
                        .report(StageProgress::new(PipelineStage::Transcribe, 1.0))
                        .await;
                }
                return Ok(transcript);
            }
        };
        let result = self
            .transcribe_parts(&parts, config, progress)
            .await;
        let _ = tokio::fs::remove_dir_all(&temp_dir).await;
        result
    }

    async fn transcribe_parts(
        &self,
        parts: &[PathBuf],
        config: &TranscribeConfig,
        progress: Option<&dyn ProgressReporter>,
    ) -> Result<Transcript, MediaError> {
        let mut combined = Transcript {
            language: None,
            segments: Vec::new(),
        };
        let mut offset_secs = 0.0_f64;
        for (index, part) in parts.iter().enumerate() {
            let part_transcript = self.transcribe_single(part, config).await?;
            if combined.language.is_none() {
                combined.language = part_transcript.language;
            }
            for mut segment in part_transcript.segments {
                segment.start += offset_secs;
                segment.end += offset_secs;
                combined.segments.push(segment);
            }
            offset_secs += crate::ffmpeg::probe_duration_secs(part)
                .await
                .unwrap_or(0.0)
                .max(0.0);
            if let Some(reporter) = progress {
                reporter
                    .report(StageProgress::new(
                        PipelineStage::Transcribe,
                        (index + 1) as f64 / parts.len() as f64,
                    ))
                    .await;
            }
        }
        Ok(combined)
    }

    async fn transcribe_single(
        &self,
        path: &Path,
        config: &TranscribeConfig,
    ) -> Result<Transcript, MediaError> {
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|e| MediaError::Io(format!("could not read audio file: {e}")))?;
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("audio")
            .to_string();

        let mut form = reqwest::multipart::Form::new()
            .part(
                "file",
                reqwest::multipart::Part::bytes(bytes).file_name(filename),
            )
            .text("model", config.model.clone())
            .text("response_format", "verbose_json")
            .text("timestamp_granularities[]", "segment");
        if let Some(language) = config.language.as_ref().filter(|l| !l.trim().is_empty()) {
            form = form.text("language", language.clone());
        }

        let url = format!(
            "{}/audio/transcriptions",
            config.base_url.trim_end_matches('/')
        );
        let mut request = self.client.post(url).multipart(form);
        if let Some(key) = config.api_key.as_deref().filter(|k| !k.is_empty()) {
            request = request.bearer_auth(key);
        }

        let response = request
            .send()
            .await
            .map_err(|e| MediaError::Http(e.to_string()))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|e| MediaError::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(MediaError::Status(format!(
                "transcription request returned {status}: {}",
                snippet(&body)
            )));
        }

        let parsed: TranscribeResponse = serde_json::from_str(&body)
            .map_err(|e| MediaError::Parse(format!("invalid transcription JSON: {e}")))?;
        Ok(to_transcript(parsed, config.language.clone()))
    }
}

async fn split_audio(
    source: &Path,
    temp_dir: &Path,
    segment_secs: f64,
) -> Result<Vec<PathBuf>, MediaError> {
    tokio::fs::create_dir_all(temp_dir)
        .await
        .map_err(|e| MediaError::Io(format!("could not create temp audio dir: {e}")))?;
    let pattern = temp_dir.join("part_%03d.mp3");
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-i",
            source.to_str().unwrap_or(""),
            "-f",
            "segment",
            "-segment_time",
            &format!("{segment_secs:.3}"),
            "-c",
            "copy",
            pattern.to_string_lossy().as_ref(),
        ])
        .stdin(Stdio::null())
        .status()
        .await
        .map_err(|e| MediaError::Io(format!("could not run ffmpeg segment: {e}")))?;
    if !status.success() {
        return Err(MediaError::Process("ffmpeg segment failed".to_string()));
    }
    let mut parts: Vec<PathBuf> = Vec::new();
    let mut entries = tokio::fs::read_dir(temp_dir)
        .await
        .map_err(|e| MediaError::Io(format!("could not list parts: {e}")))?;
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|e| MediaError::Io(format!("could not read parts: {e}")))?
    {
        let path = entry.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("part_") && name.ends_with(".mp3"))
        {
            parts.push(path);
        }
    }
    parts.sort();
    Ok(parts)
}

impl Default for OpenAiTranscriber {
    fn default() -> Self {
        Self::new(60).expect("valid reqwest client config")
    }
}

fn snippet(body: &str) -> String {
    body.trim().chars().take(300).collect()
}

#[derive(Deserialize)]
struct TranscribeResponse {
    text: Option<String>,
    language: Option<String>,
    segments: Option<Vec<TranscribeSegment>>,
}

#[derive(Deserialize)]
struct TranscribeSegment {
    start: f64,
    end: f64,
    #[serde(default)]
    text: String,
}

fn to_transcript(response: TranscribeResponse, config_language: Option<String>) -> Transcript {
    let language = config_language
        .filter(|l| !l.trim().is_empty())
        .or_else(|| response.language.filter(|l| !l.trim().is_empty()));

    let mut segments: Vec<TranscriptSegment> = response
        .segments
        .unwrap_or_default()
        .into_iter()
        .map(|s| TranscriptSegment {
            start: s.start,
            end: s.end,
            text: s.text,
        })
        .collect();

    if segments.is_empty() {
        if let Some(text) = response.text.filter(|t| !t.trim().is_empty()) {
            segments.push(TranscriptSegment {
                start: 0.0,
                end: 0.0,
                text,
            });
        }
    }

    Transcript { language, segments }
}
