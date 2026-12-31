use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use url::Url;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("{0}")]
    Environment(String),
    #[error("invalid configuration: {}", .0.join("; "))]
    Invalid(Vec<String>),
    #[error("invalid configuration JSON: {0}")]
    Json(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub base_url: String,
    pub bind: String,
    pub data_dir: String,
    pub endpoints: Vec<EndpointConfig>,
    pub llm: LlmConfig,
    pub transcribe: TranscribeConfig,
    pub processing: ProcessingConfig,
    pub auth: AuthConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            base_url: "http://localhost:8080".to_string(),
            bind: "0.0.0.0:8080".to_string(),
            data_dir: "./data".to_string(),
            endpoints: Vec::new(),
            llm: LlmConfig::default(),
            transcribe: TranscribeConfig::default(),
            processing: ProcessingConfig::default(),
            auth: AuthConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EndpointConfig {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmConfig {
    pub endpoint_id: Option<String>,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub max_tokens: u32,
    pub timeout_secs: u64,
    pub max_retries: u32,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            endpoint_id: None,
            base_url: "https://api.openai.com/v1".to_string(),
            api_key: None,
            model: "gpt-4o-mini".to_string(),
            max_tokens: 4096,
            timeout_secs: 300,
            max_retries: 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TranscribeConfig {
    pub endpoint_id: Option<String>,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub language: Option<String>,
    pub timeout_secs: u64,
    pub chunk_mb: u32,
}

impl Default for TranscribeConfig {
    fn default() -> Self {
        Self {
            endpoint_id: None,
            base_url: "https://api.openai.com/v1".to_string(),
            api_key: None,
            model: "whisper-1".to_string(),
            language: None,
            timeout_secs: 600,
            chunk_mb: 24,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProcessingConfig {
    pub chunk_segments: usize,
    pub overlap_segments: usize,
    pub min_confidence: f64,
    pub min_ad_length_secs: f64,
    pub merge_gap_secs: f64,
    pub fade_ms: u32,
    pub include_unprocessed: bool,
    pub auto_whitelist_new_episodes: bool,
    pub archive_episodes_to_whitelist: usize,
    pub feed_refresh_minutes: u32,
    pub cleanup_retention_days: Option<u32>,
}

impl Default for ProcessingConfig {
    fn default() -> Self {
        Self {
            chunk_segments: 60,
            overlap_segments: 30,
            min_confidence: 0.8,
            min_ad_length_secs: 14.0,
            merge_gap_secs: 60.0,
            fade_ms: 3000,
            include_unprocessed: false,
            auto_whitelist_new_episodes: true,
            archive_episodes_to_whitelist: 1,
            feed_refresh_minutes: 30,
            cleanup_retention_days: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthConfig {
    pub required: bool,
    pub admin_username: String,
    pub local_login_enabled: bool,
    pub sso: SsoConfig,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            required: false,
            admin_username: "admin".to_string(),
            local_login_enabled: true,
            sso: SsoConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SsoConfig {
    pub enabled: bool,
    pub issuer_url: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub scopes: Vec<String>,
    pub redirect_url: Option<String>,
    pub allowed_email_domains: Vec<String>,
    pub admin_email: Option<String>,
    pub button_label: String,
}

impl Default for SsoConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            issuer_url: String::new(),
            client_id: String::new(),
            client_secret: None,
            scopes: vec![
                "openid".to_string(),
                "profile".to_string(),
                "email".to_string(),
            ],
            redirect_url: None,
            allowed_email_domains: Vec::new(),
            admin_email: None,
            button_label: "Sign in with SSO".to_string(),
        }
    }
}

enum EnvKind {
    Str,
    Num,
    Float,
    Bool,
    OptNum,
    List,
}

impl Config {
    pub fn load(
        patch: Option<&str>,
        env: &BTreeMap<String, String>,
    ) -> Result<(Config, Vec<String>), ConfigError> {
        let mut value = serde_json::to_value(Config::default())
            .map_err(|e| ConfigError::Json(e.to_string()))?;

        if let Some(patch_raw) = patch {
            let patch: Value =
                serde_json::from_str(patch_raw).map_err(|e| ConfigError::Json(e.to_string()))?;
            if !patch.is_object() {
                return Err(ConfigError::Json("config patch must be an object".to_string()));
            }
            merge_json(&mut value, patch);
        }

        let mut locked = Vec::new();
        for (key, raw) in env {
            let Some(name) = key.strip_prefix("BLOOPFEED_") else {
                continue;
            };
            let Some((path, kind)) = env_binding(name) else {
                continue;
            };
            let parsed = parse_env_value(key, raw, &kind)?;
            set_path(&mut value, path, parsed);
            locked.push(path.to_string());
        }
        locked.sort();
        locked.dedup();

        let mut cfg: Config =
            serde_json::from_value(value).map_err(|e| ConfigError::Invalid(vec![e.to_string()]))?;
        cfg.apply_endpoints(&locked);
        cfg.validate()?;
        Ok((cfg, locked))
    }

    fn apply_endpoints(&mut self, locked: &[String]) {
        let is_locked = |path: &str| locked.iter().any(|item| item == path);
        if let Some(endpoint) = self
            .llm
            .endpoint_id
            .as_deref()
            .and_then(|id| self.endpoints.iter().find(|endpoint| endpoint.id == id))
            .cloned()
        {
            if !is_locked("llm.base_url") {
                self.llm.base_url = endpoint.base_url;
            }
            if !is_locked("llm.api_key") {
                self.llm.api_key = endpoint.api_key;
            }
        }
        if let Some(endpoint) = self
            .transcribe
            .endpoint_id
            .as_deref()
            .and_then(|id| self.endpoints.iter().find(|endpoint| endpoint.id == id))
            .cloned()
        {
            if !is_locked("transcribe.base_url") {
                self.transcribe.base_url = endpoint.base_url;
            }
            if !is_locked("transcribe.api_key") {
                self.transcribe.api_key = endpoint.api_key;
            }
        }
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        let mut errors = Vec::new();
        let mut endpoint_ids = std::collections::HashSet::new();
        for (index, endpoint) in self.endpoints.iter().enumerate() {
            if endpoint.id.trim().is_empty() {
                errors.push(format!("endpoints[{index}].id must not be empty"));
            } else if !endpoint_ids.insert(endpoint.id.as_str()) {
                errors.push(format!("endpoints[{index}].id must be unique"));
            }
            if endpoint.name.trim().is_empty() {
                errors.push(format!("endpoints[{index}].name must not be empty"));
            }
            if !is_http_url(&endpoint.base_url) {
                errors.push(format!(
                    "endpoints[{index}].base_url must be an http or https URL"
                ));
            }
        }
        if let Some(id) = &self.llm.endpoint_id {
            if !self.endpoints.iter().any(|endpoint| &endpoint.id == id) {
                errors.push("llm.endpoint_id must reference a configured endpoint".to_string());
            }
        }
        if let Some(id) = &self.transcribe.endpoint_id {
            if !self.endpoints.iter().any(|endpoint| &endpoint.id == id) {
                errors.push(
                    "transcribe.endpoint_id must reference a configured endpoint".to_string(),
                );
            }
        }
        if !is_http_url(&self.base_url) {
            errors.push(format!(
                "base_url must be an http or https URL, got {:?}",
                self.base_url
            ));
        }
        if !is_http_url(&self.llm.base_url) {
            errors.push("llm.base_url must be an http or https URL".to_string());
        }
        if !is_http_url(&self.transcribe.base_url) {
            errors.push("transcribe.base_url must be an http or https URL".to_string());
        }
        if self.llm.model.trim().is_empty() {
            errors.push("llm.model must not be empty".to_string());
        }
        if self.llm.max_tokens == 0 {
            errors.push("llm.max_tokens must be greater than zero".to_string());
        }
        if self.transcribe.model.trim().is_empty() {
            errors.push("transcribe.model must not be empty".to_string());
        }
        if self.processing.chunk_segments == 0 {
            errors.push("processing.chunk_segments must be greater than zero".to_string());
        }
        if self.processing.overlap_segments >= self.processing.chunk_segments {
            errors.push(
                "processing.overlap_segments must be smaller than processing.chunk_segments"
                    .to_string(),
            );
        }
        if !self.processing.min_confidence.is_finite()
            || !(0.0..=1.0).contains(&self.processing.min_confidence)
        {
            errors.push("processing.min_confidence must be between 0 and 1".to_string());
        }
        if !self.processing.min_ad_length_secs.is_finite()
            || self.processing.min_ad_length_secs < 0.0
        {
            errors.push("processing.min_ad_length_secs must be zero or greater".to_string());
        }
        if !self.processing.merge_gap_secs.is_finite() || self.processing.merge_gap_secs < 0.0 {
            errors.push("processing.merge_gap_secs must be zero or greater".to_string());
        }
        if self.processing.feed_refresh_minutes == 0 {
            errors.push("processing.feed_refresh_minutes must be greater than zero".to_string());
        }
        if self.auth.sso.enabled {
            if !is_http_url(&self.auth.sso.issuer_url) {
                errors.push("auth.sso.issuer_url must be an http or https URL".to_string());
            }
            if self.auth.sso.client_id.trim().is_empty() {
                errors.push("auth.sso.client_id must not be empty".to_string());
            }
        }
        if let Some(redirect_url) = &self.auth.sso.redirect_url {
            if !is_http_url(redirect_url) {
                errors.push("auth.sso.redirect_url must be an http or https URL".to_string());
            }
        }
        if self.auth.sso.button_label.trim().is_empty() {
            errors.push("auth.sso.button_label must not be empty".to_string());
        }
        if self.auth.required && !self.auth.local_login_enabled && !self.auth.sso.enabled {
            errors.push(
                "auth.local_login_enabled cannot be false when auth.required is true and SSO is disabled"
                    .to_string(),
            );
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(ConfigError::Invalid(errors))
        }
    }

    pub fn redacted_json(&self) -> Value {
        let mut value = serde_json::to_value(self).unwrap_or(Value::Null);
        if let Some(endpoints) = value.get_mut("endpoints").and_then(Value::as_array_mut) {
            for endpoint in endpoints {
                if let Some(obj) = endpoint.as_object_mut() {
                    let set = obj
                        .get("api_key")
                        .and_then(Value::as_str)
                        .is_some_and(|raw| !raw.is_empty());
                    obj.insert("api_key".to_string(), Value::Null);
                    obj.insert("api_key_set".to_string(), Value::Bool(set));
                }
            }
        }
        if let Some(llm) = value.get_mut("llm").and_then(Value::as_object_mut) {
            let set = llm
                .get("api_key")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty());
            llm.insert("api_key".to_string(), Value::Null);
            llm.insert("api_key_set".to_string(), Value::Bool(set));
        }
        if let Some(transcribe) = value.get_mut("transcribe").and_then(Value::as_object_mut) {
            let set = transcribe
                .get("api_key")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty());
            transcribe.insert("api_key".to_string(), Value::Null);
            transcribe.insert("api_key_set".to_string(), Value::Bool(set));
        }
        if let Some(sso) = value
            .get_mut("auth")
            .and_then(|auth| auth.get_mut("sso"))
            .and_then(Value::as_object_mut)
        {
            let set = sso
                .get("client_secret")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty());
            sso.insert("client_secret".to_string(), Value::Null);
            sso.insert("client_secret_set".to_string(), Value::Bool(set));
        }
        value
    }
}

fn is_http_url(raw: &str) -> bool {
    Url::parse(raw)
        .map(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
        .unwrap_or(false)
}

fn env_binding(name: &str) -> Option<(&'static str, EnvKind)> {
    Some(match name {
        "BASE_URL" => ("base_url", EnvKind::Str),
        "BIND" => ("bind", EnvKind::Str),
        "DATA_DIR" => ("data_dir", EnvKind::Str),
        "LLM_BASE_URL" => ("llm.base_url", EnvKind::Str),
        "LLM_API_KEY" => ("llm.api_key", EnvKind::Str),
        "LLM_MODEL" => ("llm.model", EnvKind::Str),
        "LLM_MAX_TOKENS" => ("llm.max_tokens", EnvKind::Num),
        "LLM_TIMEOUT_SECS" => ("llm.timeout_secs", EnvKind::Num),
        "LLM_MAX_RETRIES" => ("llm.max_retries", EnvKind::Num),
        "TRANSCRIBE_BASE_URL" => ("transcribe.base_url", EnvKind::Str),
        "TRANSCRIBE_API_KEY" => ("transcribe.api_key", EnvKind::Str),
        "TRANSCRIBE_MODEL" => ("transcribe.model", EnvKind::Str),
        "TRANSCRIBE_LANGUAGE" => ("transcribe.language", EnvKind::Str),
        "TRANSCRIBE_TIMEOUT_SECS" => ("transcribe.timeout_secs", EnvKind::Num),
        "TRANSCRIBE_CHUNK_MB" => ("transcribe.chunk_mb", EnvKind::Num),
        "CHUNK_SEGMENTS" => ("processing.chunk_segments", EnvKind::Num),
        "OVERLAP_SEGMENTS" => ("processing.overlap_segments", EnvKind::Num),
        "MIN_CONFIDENCE" => ("processing.min_confidence", EnvKind::Float),
        "MIN_AD_LENGTH_SECS" => ("processing.min_ad_length_secs", EnvKind::Float),
        "MERGE_GAP_SECS" => ("processing.merge_gap_secs", EnvKind::Float),
        "FADE_MS" => ("processing.fade_ms", EnvKind::Num),
        "INCLUDE_UNPROCESSED" => ("processing.include_unprocessed", EnvKind::Bool),
        "AUTO_WHITELIST_NEW_EPISODES" => {
            ("processing.auto_whitelist_new_episodes", EnvKind::Bool)
        }
        "ARCHIVE_EPISODES" => ("processing.archive_episodes_to_whitelist", EnvKind::Num),
        "FEED_REFRESH_MINUTES" => ("processing.feed_refresh_minutes", EnvKind::Num),
        "CLEANUP_RETENTION_DAYS" => ("processing.cleanup_retention_days", EnvKind::OptNum),
        "REQUIRE_AUTH" => ("auth.required", EnvKind::Bool),
        "ADMIN_USERNAME" => ("auth.admin_username", EnvKind::Str),
        "LOCAL_LOGIN_ENABLED" => ("auth.local_login_enabled", EnvKind::Bool),
        "SSO_ENABLED" => ("auth.sso.enabled", EnvKind::Bool),
        "SSO_ISSUER_URL" => ("auth.sso.issuer_url", EnvKind::Str),
        "SSO_CLIENT_ID" => ("auth.sso.client_id", EnvKind::Str),
        "SSO_CLIENT_SECRET" => ("auth.sso.client_secret", EnvKind::Str),
        "SSO_SCOPES" => ("auth.sso.scopes", EnvKind::List),
        "SSO_REDIRECT_URL" => ("auth.sso.redirect_url", EnvKind::Str),
        "SSO_ALLOWED_EMAIL_DOMAINS" => ("auth.sso.allowed_email_domains", EnvKind::List),
        "SSO_ADMIN_EMAIL" => ("auth.sso.admin_email", EnvKind::Str),
        "SSO_BUTTON_LABEL" => ("auth.sso.button_label", EnvKind::Str),
        _ => return None,
    })
}

fn parse_env_value(key: &str, raw: &str, kind: &EnvKind) -> Result<Value, ConfigError> {
    let trimmed = raw.trim();
    let bad = |detail: &str| {
        ConfigError::Environment(format!("invalid value for {key}: {detail}"))
    };
    match kind {
        EnvKind::Str => Ok(Value::String(trimmed.to_string())),
        EnvKind::Num => trimmed
            .parse::<u64>()
            .map(|n| Value::Number(n.into()))
            .map_err(|_| bad("expected a non-negative integer")),
        EnvKind::Float => trimmed
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .ok_or_else(|| bad("expected a finite number")),
        EnvKind::Bool => match trimmed.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(Value::Bool(true)),
            "0" | "false" | "no" | "off" => Ok(Value::Bool(false)),
            _ => Err(bad("expected true or false")),
        },
        EnvKind::OptNum => {
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
                Ok(Value::Null)
            } else {
                trimmed
                    .parse::<u32>()
                    .map(|n| Value::Number(n.into()))
                    .map_err(|_| bad("expected a non-negative integer or none"))
            }
        }
        EnvKind::List => Ok(Value::Array(
            trimmed
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(|item| Value::String(item.to_string()))
                .collect(),
        )),
    }
}

fn merge_json(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            for (key, value) in patch_map {
                match base_map.get_mut(&key) {
                    Some(existing) => merge_json(existing, value),
                    None => {
                        base_map.insert(key, value);
                    }
                }
            }
        }
        (base, patch) => *base = patch,
    }
}

fn set_path(root: &mut Value, path: &str, value: Value) {
    let parts: Vec<&str> = path.split('.').collect();
    let Some((last, ancestors)) = parts.split_last() else {
        return;
    };
    let mut current = root;
    for part in ancestors {
        let Some(map) = current.as_object_mut() else {
            return;
        };
        current = map
            .entry((*part).to_string())
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
    }
    if let Some(map) = current.as_object_mut() {
        map.insert((*last).to_string(), value);
    }
}
