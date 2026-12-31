use std::path::Path;
use std::time::Duration;

use bloopfeed_core::config::TranscribeConfig;
use bloopfeed_core::transcript::{Transcript, TranscriptSegment};
use serde::Deserialize;

use crate::MediaError;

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
