use std::time::Duration;

use bloopfeed_core::detection::{parse_model_output, DetectionResponse};
use serde::Deserialize;
use serde_json::json;

use crate::MediaError;

pub struct OpenAiClassifier {
    client: reqwest::Client,
    base_url: String,
    api_key: Option<String>,
    model: String,
    max_tokens: u32,
}

impl OpenAiClassifier {
    pub fn new(
        base_url: impl Into<String>,
        api_key: Option<String>,
        model: impl Into<String>,
        max_tokens: u32,
        timeout_secs: u64,
    ) -> Result<Self, MediaError> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs))
            .build()
            .map_err(|e| MediaError::Http(e.to_string()))?;
        Ok(Self {
            client,
            base_url: base_url.into(),
            api_key,
            model: model.into(),
            max_tokens,
        })
    }

    pub async fn classify(
        &self,
        chunk_index: usize,
        system_prompt: &str,
        user_prompt: &str,
    ) -> Result<DetectionResponse, MediaError> {
        let url = format!("{}/chat/completions", self.base_url.trim_end_matches('/'));
        let body = json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": system_prompt},
                {"role": "user", "content": user_prompt},
            ],
            "temperature": 0,
            "max_tokens": self.max_tokens,
        });
        let mut request = self.client.post(url).json(&body);
        if let Some(key) = self.api_key.as_deref().filter(|k| !k.is_empty()) {
            request = request.bearer_auth(key);
        }

        let response = request
            .send()
            .await
            .map_err(|e| MediaError::Http(e.to_string()))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| MediaError::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(MediaError::Status(format!(
                "chat completion returned {status}: {}",
                snippet(&text)
            )));
        }

        let parsed: ChatResponse = serde_json::from_str(&text)
            .map_err(|e| MediaError::Parse(format!("chunk {chunk_index}: invalid response: {e}")))?;
        let choice = parsed
            .choices
            .and_then(|mut choices| {
                if choices.is_empty() {
                    None
                } else {
                    Some(choices.remove(0))
                }
            })
            .ok_or_else(|| {
                MediaError::Parse(format!("chunk {chunk_index}: response has no choices"))
            })?;
        let content = choice
            .message
            .and_then(|m| m.content)
            .filter(|c| !c.trim().is_empty())
            .ok_or_else(|| {
                MediaError::Parse(format!("chunk {chunk_index}: model returned empty content"))
            })?;

        parse_model_output(&content)
            .map_err(|e| MediaError::Parse(format!("chunk {chunk_index}: {e}")))
    }
}

fn snippet(body: &str) -> String {
    body.trim().chars().take(300).collect()
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Option<Vec<ChatChoice>>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: Option<ChatMessage>,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: Option<String>,
}
