use std::collections::BTreeMap;

use bloopfeed_core::config::{Config, ConfigError};

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn defaults_are_valid() {
    let cfg = Config::default();
    assert!(cfg.validate().is_ok());
    assert_eq!(cfg.processing.chunk_segments, 60);
    assert_eq!(cfg.processing.overlap_segments, 30);
    assert!(cfg.processing.overlap_segments < cfg.processing.chunk_segments);
    assert!(cfg.base_url.starts_with("http"));
}

#[test]
fn patch_overrides_nested_fields_and_keeps_defaults() {
    let patch = r#"{"llm":{"model":"custom-model"},"processing":{"chunk_segments":20,"overlap_segments":5}}"#;
    let (cfg, locked) = Config::load(Some(patch), &BTreeMap::new()).unwrap();
    assert!(locked.is_empty());
    assert_eq!(cfg.llm.model, "custom-model");
    assert_eq!(cfg.processing.chunk_segments, 20);
    assert_eq!(cfg.processing.overlap_segments, 5);
    assert_eq!(cfg.llm.max_tokens, Config::default().llm.max_tokens);
}

#[test]
fn env_overrides_patch_and_reports_locked_field() {
    let patch = r#"{"llm":{"model":"from-db"}}"#;
    let (cfg, locked) = Config::load(
        Some(patch),
        &env(&[
            ("BLOOPFEED_LLM_MODEL", "from-env"),
            ("BLOOPFEED_BASE_URL", "https://podcasts.example.com"),
        ]),
    )
    .unwrap();
    assert_eq!(cfg.llm.model, "from-env");
    assert_eq!(cfg.base_url, "https://podcasts.example.com");
    assert!(locked.contains(&"llm.model".to_string()));
    assert!(locked.contains(&"base_url".to_string()));
}

#[test]
fn env_supports_secrets_booleans_and_optional_values() {
    let (cfg, locked) = Config::load(
        None,
        &env(&[
            ("BLOOPFEED_LLM_API_KEY", "secret-llm"),
            ("BLOOPFEED_TRANSCRIBE_API_KEY", "secret-stt"),
            ("BLOOPFEED_REQUIRE_AUTH", "yes"),
            ("BLOOPFEED_INCLUDE_UNPROCESSED", "off"),
            ("BLOOPFEED_AUTO_WHITELIST_NEW_EPISODES", "false"),
            ("BLOOPFEED_CLEANUP_RETENTION_DAYS", "none"),
            ("BLOOPFEED_LLM_MODEL", "qwen4-35b-a3b"),
        ]),
    )
    .unwrap();
    assert_eq!(cfg.llm.api_key.as_deref(), Some("secret-llm"));
    assert_eq!(cfg.transcribe.api_key.as_deref(), Some("secret-stt"));
    assert!(cfg.auth.required);
    assert!(!cfg.processing.include_unprocessed);
    assert!(!cfg.processing.auto_whitelist_new_episodes);
    assert_eq!(cfg.processing.cleanup_retention_days, None);
    assert!(locked.contains(&"transcribe.api_key".to_string()));
}

#[test]
fn env_rejects_invalid_values_with_variable_name() {
    let err = Config::load(None, &env(&[("BLOOPFEED_CHUNK_SEGMENTS", "many")])).unwrap_err();
    match err {
        ConfigError::Environment(msg) => assert!(msg.contains("BLOOPFEED_CHUNK_SEGMENTS")),
        other => panic!("unexpected error: {other:?}"),
    }
    let err = Config::load(None, &env(&[("BLOOPFEED_REQUIRE_AUTH", "maybe")])).unwrap_err();
    assert!(err.to_string().contains("BLOOPFEED_REQUIRE_AUTH"));
}

#[test]
fn validation_reports_overlap_chunk_and_confidence_errors() {
    let patch = r#"{"processing":{"chunk_segments":10,"overlap_segments":10,"min_confidence":2.0},"base_url":"ftp://bad"}"#;
    let err = Config::load(Some(patch), &BTreeMap::new()).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("overlap_segments"));
    assert!(text.contains("min_confidence"));
    assert!(text.contains("base_url"));
}

#[test]
fn redacted_json_hides_secrets() {
    let (cfg, _) = Config::load(
        None,
        &env(&[
            ("BLOOPFEED_LLM_API_KEY", "super-secret-llm"),
            ("BLOOPFEED_TRANSCRIBE_API_KEY", "super-secret-stt"),
        ]),
    )
    .unwrap();
    let value = cfg.redacted_json();
    let text = value.to_string();
    assert!(!text.contains("super-secret-llm"));
    assert!(!text.contains("super-secret-stt"));
    assert_eq!(value["llm"]["api_key"], serde_json::Value::Null);
    assert_eq!(value["llm"]["api_key_set"], true);
    assert_eq!(value["transcribe"]["api_key_set"], true);
}

#[test]
fn invalid_json_patch_is_an_error() {
    assert!(Config::load(Some("{bad"), &BTreeMap::new()).is_err());
}

#[test]
fn auth_and_sso_defaults() {
    let cfg = Config::default();
    assert!(cfg.auth.local_login_enabled);
    assert!(!cfg.auth.sso.enabled);
    assert_eq!(cfg.auth.sso.issuer_url, "");
    assert_eq!(cfg.auth.sso.client_id, "");
    assert_eq!(cfg.auth.sso.client_secret, None);
    assert_eq!(
        cfg.auth.sso.scopes,
        vec!["openid".to_string(), "profile".to_string(), "email".to_string()]
    );
    assert_eq!(cfg.auth.sso.redirect_url, None);
    assert!(cfg.auth.sso.allowed_email_domains.is_empty());
    assert_eq!(cfg.auth.sso.admin_email, None);
    assert_eq!(cfg.auth.sso.button_label, "Sign in with SSO");
}

#[test]
fn env_parses_sso_settings_and_lists() {
    let (cfg, locked) = Config::load(
        None,
        &env(&[
            ("BLOOPFEED_LOCAL_LOGIN_ENABLED", "false"),
            ("BLOOPFEED_SSO_ENABLED", "true"),
            ("BLOOPFEED_SSO_ISSUER_URL", "https://id.example.com"),
            ("BLOOPFEED_SSO_CLIENT_ID", "bloopfeed"),
            ("BLOOPFEED_SSO_CLIENT_SECRET", "sso-secret"),
            ("BLOOPFEED_SSO_SCOPES", " openid , profile,email , "),
            ("BLOOPFEED_SSO_REDIRECT_URL", "https://pod.example.com/api/auth/oidc/callback"),
            ("BLOOPFEED_SSO_ALLOWED_EMAIL_DOMAINS", "Example.com, corp.example "),
            ("BLOOPFEED_SSO_ADMIN_EMAIL", "admin@example.com"),
            ("BLOOPFEED_SSO_BUTTON_LABEL", "Use company login"),
        ]),
    )
    .unwrap();
    assert!(!cfg.auth.local_login_enabled);
    assert!(cfg.auth.sso.enabled);
    assert_eq!(cfg.auth.sso.issuer_url, "https://id.example.com");
    assert_eq!(cfg.auth.sso.client_id, "bloopfeed");
    assert_eq!(cfg.auth.sso.client_secret.as_deref(), Some("sso-secret"));
    assert_eq!(
        cfg.auth.sso.scopes,
        vec!["openid".to_string(), "profile".to_string(), "email".to_string()]
    );
    assert_eq!(
        cfg.auth.sso.redirect_url.as_deref(),
        Some("https://pod.example.com/api/auth/oidc/callback")
    );
    assert_eq!(
        cfg.auth.sso.allowed_email_domains,
        vec!["Example.com".to_string(), "corp.example".to_string()]
    );
    assert_eq!(cfg.auth.sso.admin_email.as_deref(), Some("admin@example.com"));
    assert_eq!(cfg.auth.sso.button_label, "Use company login");
    for field in [
        "auth.local_login_enabled",
        "auth.sso.enabled",
        "auth.sso.issuer_url",
        "auth.sso.client_id",
        "auth.sso.client_secret",
        "auth.sso.scopes",
        "auth.sso.redirect_url",
        "auth.sso.allowed_email_domains",
        "auth.sso.admin_email",
        "auth.sso.button_label",
    ] {
        assert!(locked.contains(&field.to_string()), "missing locked {field}");
    }
}

#[test]
fn env_empty_list_becomes_empty_array() {
    let (cfg, _) = Config::load(None, &env(&[("BLOOPFEED_SSO_ALLOWED_EMAIL_DOMAINS", " , ")])).unwrap();
    assert!(cfg.auth.sso.allowed_email_domains.is_empty());
}

#[test]
fn sso_validation_requires_issuer_client_id_urls_and_label() {
    let patch = r#"{"auth":{"local_login_enabled":false,"sso":{"enabled":true,"issuer_url":"ftp://bad","client_id":"","redirect_url":"not a url","button_label":" "}}}"#;
    let err = Config::load(Some(patch), &BTreeMap::new()).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("auth.sso.issuer_url"));
    assert!(text.contains("auth.sso.client_id"));
    assert!(text.contains("auth.sso.redirect_url"));
    assert!(text.contains("auth.sso.button_label"));

    let ok = r#"{"auth":{"local_login_enabled":false,"sso":{"enabled":true,"issuer_url":"https://id.example.com","client_id":"bloopfeed"}}}"#;
    assert!(Config::load(Some(ok), &BTreeMap::new()).is_ok());
}

#[test]
fn required_auth_needs_at_least_one_login_method() {
    let patch = r#"{"auth":{"required":true,"local_login_enabled":false}}"#;
    let err = Config::load(Some(patch), &BTreeMap::new()).unwrap_err();
    assert!(err.to_string().contains("local_login_enabled"));
    assert!(Config::load(
        Some(r#"{"auth":{"required":true,"local_login_enabled":false,"sso":{"enabled":true,"issuer_url":"https://id.example.com","client_id":"bloopfeed"}}}"#),
        &BTreeMap::new()
    )
    .is_ok());
    assert!(Config::load(
        Some(r#"{"auth":{"required":true,"local_login_enabled":true}}"#),
        &BTreeMap::new()
    )
    .is_ok());
}

#[test]
fn redacted_json_hides_sso_client_secret() {
    let (cfg, _) = Config::load(None, &env(&[("BLOOPFEED_SSO_CLIENT_SECRET", "super-secret-sso")])).unwrap();
    let value = cfg.redacted_json();
    assert!(!value.to_string().contains("super-secret-sso"));
    assert_eq!(value["auth"]["sso"]["client_secret"], serde_json::Value::Null);
    assert_eq!(value["auth"]["sso"]["client_secret_set"], true);

    let empty = Config::default().redacted_json();
    assert_eq!(empty["auth"]["sso"]["client_secret_set"], false);
}

#[test]
fn named_endpoints_resolve_llm_and_transcribe_urls_and_keys() {
    let patch = r#"{
        "endpoints": [
            {"id": "local", "name": "Local", "base_url": "http://local:8080/v1", "api_key": "local-key"},
            {"id": "cloud", "name": "Cloud", "base_url": "https://api.example.com/v1"}
        ],
        "llm": {"endpoint_id": "local", "model": "qwen4-35b-a3b"},
        "transcribe": {"endpoint_id": "local", "model": "whisper-large-v3-turbo"}
    }"#;
    let (cfg, _) = Config::load(Some(patch), &BTreeMap::new()).unwrap();
    assert_eq!(cfg.llm.endpoint_id.as_deref(), Some("local"));
    assert_eq!(cfg.llm.base_url, "http://local:8080/v1");
    assert_eq!(cfg.llm.api_key.as_deref(), Some("local-key"));
    assert_eq!(cfg.llm.model, "qwen4-35b-a3b");
    assert_eq!(cfg.transcribe.endpoint_id.as_deref(), Some("local"));
    assert_eq!(cfg.transcribe.base_url, "http://local:8080/v1");
    assert_eq!(cfg.transcribe.api_key.as_deref(), Some("local-key"));
}

#[test]
fn env_overrides_selected_endpoint_url_and_key() {
    let patch = r#"{
        "endpoints": [{"id": "local", "name": "Local", "base_url": "http://local/v1", "api_key": "local-key"}],
        "llm": {"endpoint_id": "local"}
    }"#;
    let (cfg, locked) = Config::load(
        Some(patch),
        &env(&[
            ("BLOOPFEED_LLM_BASE_URL", "https://env.example.com/v1"),
            ("BLOOPFEED_LLM_API_KEY", "env-key"),
        ]),
    )
    .unwrap();
    assert_eq!(cfg.llm.base_url, "https://env.example.com/v1");
    assert_eq!(cfg.llm.api_key.as_deref(), Some("env-key"));
    assert!(locked.contains(&"llm.base_url".to_string()));
    assert!(locked.contains(&"llm.api_key".to_string()));
}

#[test]
fn validation_reports_endpoint_errors() {
    let patch = r#"{
        "endpoints": [
            {"id": "a", "name": "A", "base_url": "ftp://bad"},
            {"id": "a", "name": "", "base_url": "http://ok/v1"}
        ],
        "llm": {"endpoint_id": "missing"},
        "transcribe": {"endpoint_id": "also-missing"}
    }"#;
    let err = Config::load(Some(patch), &BTreeMap::new()).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("endpoints[0].base_url"));
    assert!(text.contains("endpoints[1].id"));
    assert!(text.contains("endpoints[1].name"));
    assert!(text.contains("llm.endpoint_id"));
    assert!(text.contains("transcribe.endpoint_id"));
}

#[test]
fn redacted_json_hides_endpoint_api_keys() {
    let patch = r#"{
        "endpoints": [{"id": "local", "name": "Local", "base_url": "http://local/v1", "api_key": "endpoint-secret"}]
    }"#;
    let (cfg, _) = Config::load(Some(patch), &BTreeMap::new()).unwrap();
    let value = cfg.redacted_json();
    assert!(!value.to_string().contains("endpoint-secret"));
    assert_eq!(value["endpoints"][0]["api_key"], serde_json::Value::Null);
    assert_eq!(value["endpoints"][0]["api_key_set"], true);
}
