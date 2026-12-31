use async_trait::async_trait;
use serde::Deserialize;

#[async_trait]
pub trait ModelLister: Send + Sync {
    async fn list_models(
        &self,
        base_url: &str,
        api_key: Option<&str>,
    ) -> Result<Vec<String>, String>;
}

pub struct OpenAiModelLister {
    client: reqwest::Client,
}

impl OpenAiModelLister {
    pub fn new(timeout_secs: u64) -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(timeout_secs.max(1)))
            .user_agent("bloopfeed/0.1")
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { client })
    }
}

#[async_trait]
impl ModelLister for OpenAiModelLister {
    async fn list_models(
        &self,
        base_url: &str,
        api_key: Option<&str>,
    ) -> Result<Vec<String>, String> {
        let url = format!("{}/models", base_url.trim_end_matches('/'));
        let mut request = self.client.get(url);
        if let Some(key) = api_key.map(str::trim).filter(|key| !key.is_empty()) {
            request = request.bearer_auth(key);
        }
        let response = request
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let body = response.text().await.map_err(|e| e.to_string())?;
        parse_models_json(&body)
    }
}

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    #[serde(default)]
    data: Vec<ModelItem>,
}

#[derive(Debug, Deserialize)]
struct ModelItem {
    id: String,
}

fn parse_models_json(body: &str) -> Result<Vec<String>, String> {
    let parsed: ModelsResponse =
        serde_json::from_str(body).map_err(|e| format!("invalid model list response: {e}"))?;
    let mut ids: Vec<String> = parsed
        .data
        .into_iter()
        .map(|item| item.id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts_model_ids() {
        let body = r#"{"object":"list","data":[{"id":"whisper-large-v3-turbo"},{"id":"qwen4-35b-a3b"},{"id":""},{"id":"qwen4-35b-a3b"}]}"#;
        assert_eq!(
            parse_models_json(body).unwrap(),
            vec!["qwen4-35b-a3b".to_string(), "whisper-large-v3-turbo".to_string()]
        );
    }
}
