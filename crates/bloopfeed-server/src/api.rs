use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use axum::body::Body;
use axum::extract::{Path, RawQuery, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use bloopfeed_core::auth::{
    generate_token, hash_token, verify_password,
};
use bloopfeed_core::config::Config;
use bloopfeed_core::feed::{is_title_excluded, EpisodeStatus};
use bloopfeed_core::rss::{
    render_feed_etag, render_feed_xml, RenderEpisode, RenderFeed,
};
use bloopfeed_store::{
    EpisodeRecord, FeedRecord, JobRecord, NewFeedToken, NewOidcFlow, NewSession, Store,
    StoreError,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

use crate::catalog::PodcastCatalog;
use crate::models::ModelLister;
use crate::sync::{add_feed, refresh_feed, FeedFetcher, SyncError, DEFAULT_MAX_ATTEMPTS};
use crate::Clock;

const SESSION_COOKIE: &str = "bloopfeed_session";
const SESSION_DAYS: i64 = 30;

#[derive(Clone)]
pub struct AppState {
    pub store: Store,
    pub config: Arc<RwLock<Config>>,
    pub env: BTreeMap<String, String>,
    pub feed_fetcher: Arc<dyn FeedFetcher>,
    pub catalog: Arc<dyn PodcastCatalog>,
    pub model_lister: Arc<dyn ModelLister>,
    pub web_dir: Option<std::path::PathBuf>,
    pub clock: Arc<dyn Clock>,
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/me", get(me))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/auth/oidc/login", get(oidc_login))
        .route("/api/auth/oidc/callback", get(oidc_callback))
        .route("/api/feeds", get(list_feeds).post(create_feed))
        .route("/api/feeds/{id}", delete(delete_feed))
        .route("/api/feeds/{id}/refresh", post(refresh_feed_route))
        .route("/api/feeds/{id}/episodes", get(list_episodes))
        .route("/api/feeds/{id}/tokens", post(create_feed_token))
        .route("/api/feed-tokens/{id}", delete(revoke_feed_token))
        .route("/api/episodes/{id}", patch(patch_episode))
        .route("/api/episodes/{id}/process", post(process_episode))
        .route("/api/jobs", get(list_jobs))
        .route("/api/jobs/{id}/cancel", post(cancel_job_route))
        .route("/api/config", get(get_config).put(put_config))
        .route("/api/podcasts/search", get(search_podcasts))
        .route("/api/endpoints/models", post(endpoint_models))
        .route("/feeds/{uuid}/rss.xml", get(rss_route))
        .route("/audio/{file}", get(audio_route))
        .fallback(serve_ui)
        .with_state(state)
}

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }

    fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "authentication required")
    }

    fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, message)
    }

    fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({"error": self.message}))).into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(value: StoreError) -> Self {
        Self::internal(value.to_string())
    }
}

impl From<SyncError> for ApiError {
    fn from(value: SyncError) -> Self {
        match value {
            SyncError::InvalidUrl(message) => Self::bad_request(message),
            SyncError::NotFound => Self::not_found("feed not found"),
            SyncError::Upstream(message) => Self::new(StatusCode::BAD_GATEWAY, message),
            SyncError::Store(err) => Self::from(err),
        }
    }
}

fn fmt_ts(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    for value in headers.get_all(header::COOKIE) {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(';') {
            let part = part.trim();
            if let Some(rest) = part.strip_prefix(&prefix) {
                return Some(rest.to_string());
            }
        }
    }
    None
}

fn query_param(query: Option<&str>, key: &str) -> Option<String> {
    let query = query?;
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

async fn session_username(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<String>, ApiError> {
    let Some(token) = cookie_value(headers, SESSION_COOKIE) else {
        return Ok(None);
    };
    let hash = hash_token(&token);
    Ok(state
        .store
        .get_session_username(&hash, state.clock.now())
        .await?)
}

async fn authorize_api(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<String>, ApiError> {
    let required = state.config.read().unwrap().auth.required;
    let username = session_username(state, headers).await?;
    if required && username.is_none() {
        return Err(ApiError::unauthorized());
    }
    Ok(username)
}

async fn authorize_feed(
    state: &AppState,
    headers: &HeaderMap,
    query: Option<&str>,
    feed_id: i64,
) -> Result<(), ApiError> {
    let required = state.config.read().unwrap().auth.required;
    if !required {
        return Ok(());
    }
    if session_username(state, headers).await?.is_some() {
        return Ok(());
    }
    if let Some(token) = query_param(query, "token") {
        let hash = hash_token(&token);
        if let Some(record) = state
            .store
            .verify_feed_token(&hash, state.clock.now())
            .await?
        {
            if record.feed_id.is_none() || record.feed_id == Some(feed_id) {
                return Ok(());
            }
        }
    }
    Err(ApiError::unauthorized())
}

async fn feed_summary_json(state: &AppState, feed: &FeedRecord) -> Result<Value, ApiError> {
    let episodes = state.store.list_episodes(feed.id).await?;
    let ready_count = episodes
        .iter()
        .filter(|episode| episode.status == EpisodeStatus::Ready)
        .count();
    let base = state
        .config
        .read()
        .unwrap()
        .base_url
        .trim_end_matches('/')
        .to_string();
    let feed_url = format!("{base}/feeds/{}/rss.xml", feed.uuid);
    Ok(json!({
        "id": feed.id,
        "uuid": feed.uuid,
        "title": feed.title,
        "description": feed.description,
        "author": feed.author,
        "image_url": feed.image_url,
        "rss_url": feed.rss_url,
        "feed_url": feed_url,
        "episode_count": episodes.len(),
        "ready_count": ready_count,
        "last_changed_at": fmt_ts(feed.last_changed_at),
    }))
}

fn episode_view_json(episode: &EpisodeRecord) -> Value {
    let ads = episode.ad_ranges.clone().unwrap_or_default();
    let ad_seconds: f64 = ads.iter().map(|range| range.duration()).sum();
    json!({
        "id": episode.id,
        "uuid": episode.uuid,
        "title": episode.title,
        "description": episode.description,
        "release_date": episode.release_date.map(fmt_ts),
        "duration_secs": episode.processed_duration_secs.or(episode.duration_secs),
        "image_url": episode.image_url,
        "whitelisted": episode.whitelisted,
        "status": episode.status.as_str(),
        "processing_failed": episode.processing_failed,
        "ad_count": ads.len(),
        "ad_seconds": ad_seconds,
    })
}

fn job_view_json(job: &JobRecord, episode_title: Option<&str>) -> Value {
    json!({
        "id": job.id,
        "episode_id": job.episode_id,
        "episode_title": episode_title,
        "status": job.status.as_str(),
        "attempts": job.attempts,
        "max_attempts": job.max_attempts,
        "progress": job.progress,
        "stage_progress": job.stage_progress,
        "step": job.step,
        "skipped_stages": job.skipped_stages,
        "error": job.error,
        "created_at": fmt_ts(job.created_at),
        "updated_at": fmt_ts(job.updated_at),
    })
}

async fn health() -> Json<Value> {
    Json(json!({"status": "ok"}))
}

fn session_cookie(token: &str, secure: bool) -> String {
    let secure_attr = if secure { "; Secure" } else { "" };
    format!(
        "{SESSION_COOKIE}={token}; HttpOnly; Path=/; SameSite=Lax{secure_attr}; Max-Age={}",
        SESSION_DAYS * 24 * 3600
    )
}

async fn create_session_cookie(
    state: &AppState,
    username: String,
) -> Result<String, ApiError> {
    let token = generate_token();
    let now = state.clock.now();
    state
        .store
        .create_session(&NewSession {
            token_hash: hash_token(&token),
            username,
            expires_at: now + Duration::days(SESSION_DAYS),
            created_at: now,
        })
        .await?;
    let secure = state.config.read().unwrap().base_url.starts_with("https://");
    Ok(session_cookie(&token, secure))
}

async fn me(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let config = state.config.read().unwrap().clone();
    let username = session_username(&state, &headers).await?;
    let authenticated = !config.auth.required || username.is_some();
    Ok(Json(json!({
        "authenticated": authenticated,
        "username": username,
        "auth_required": config.auth.required,
        "local_login_enabled": config.auth.local_login_enabled,
        "sso": {
            "enabled": config.auth.sso.enabled,
            "login_url": "/api/auth/oidc/login",
            "button_label": config.auth.sso.button_label,
        },
    })))
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> Result<Response, ApiError> {
    let config = state.config.read().unwrap().clone();
    if !config.auth.local_login_enabled {
        return Err(ApiError::forbidden("local login is disabled"));
    }
    let admin = state
        .store
        .get_admin()
        .await?
        .ok_or_else(ApiError::unauthorized)?;
    if !body
        .username
        .trim()
        .eq_ignore_ascii_case(config.auth.admin_username.trim())
        || !verify_password(&body.password, &admin.password_hash)
    {
        return Err(ApiError::unauthorized());
    }
    let cookie = create_session_cookie(&state, admin.username.clone()).await?;
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(json!({"username": admin.username})),
    )
        .into_response())
}

fn sanitize_return_to(raw: Option<String>) -> String {
    match raw {
        Some(value)
            if value.starts_with('/')
                && !value.starts_with("//")
                && !value.contains('\\')
                && !value.chars().any(|c| c.is_control()) =>
        {
            value
        }
        _ => "/".to_string(),
    }
}

fn redirect_response(location: &str, status: StatusCode, cookie: Option<String>) -> Response {
    let mut builder = Response::builder()
        .status(status)
        .header(header::LOCATION, location)
        .header(header::CACHE_CONTROL, "no-store");
    if let Some(cookie) = cookie {
        builder = builder.header(header::SET_COOKIE, cookie);
    }
    builder
        .body(Body::empty())
        .unwrap_or_else(|_| ApiError::internal("invalid redirect").into_response())
}

fn sso_error_redirect() -> Response {
    redirect_response("/login?sso_error=1", StatusCode::SEE_OTHER, None)
}

async fn oidc_login(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
) -> Result<Response, ApiError> {
    let config = state.config.read().unwrap().clone();
    if !config.auth.sso.enabled {
        return Err(ApiError::not_found("SSO is disabled"));
    }
    let return_to = sanitize_return_to(query_param(query.as_deref(), "return_to"));
    let auth = match crate::oidc::start_authorization(&config.auth.sso, &config.base_url).await {
        Ok(auth) => auth,
        Err(err) => {
            tracing::warn!("OIDC login failed: {err}");
            return Ok(sso_error_redirect());
        }
    };
    let crate::oidc::AuthorizationStart {
        url,
        state: flow_state,
        nonce,
        pkce_verifier,
    } = auth;
    let now = state.clock.now();
    state
        .store
        .create_oidc_flow(&NewOidcFlow {
            state: flow_state,
            nonce,
            pkce_verifier,
            redirect_to: Some(return_to),
            created_at: now,
            expires_at: now + Duration::minutes(10),
        })
        .await?;
    Ok(redirect_response(
        url.as_str(),
        StatusCode::FOUND,
        None,
    ))
}

async fn oidc_callback(
    State(state): State<AppState>,
    RawQuery(query): RawQuery,
) -> Result<Response, ApiError> {
    let config = state.config.read().unwrap().clone();
    if !config.auth.sso.enabled {
        return Err(ApiError::not_found("SSO is disabled"));
    }
    let query = query.as_deref();
    let error = query_param(query, "error");
    let code = query_param(query, "code");
    let state_param = query_param(query, "state");

    let flow = match state_param.as_deref() {
        Some(raw_state) => match state.store.take_oidc_flow(raw_state, state.clock.now()).await {
            Ok(flow) => flow,
            Err(err) => {
                tracing::warn!("OIDC flow lookup failed: {err}");
                None
            }
        },
        None => None,
    };

    if let Some(error) = error {
        tracing::warn!("OIDC provider returned error: {error}");
        return Ok(sso_error_redirect());
    }
    let (Some(code), Some(flow)) = (code, flow) else {
        tracing::warn!("OIDC callback is missing a code or a valid state");
        return Ok(sso_error_redirect());
    };

    let identity = match crate::oidc::exchange_code(
        &config.auth.sso,
        &config.base_url,
        code,
        flow.nonce,
        flow.pkce_verifier,
    )
    .await
    {
        Ok(identity) => identity,
        Err(err) => {
            tracing::warn!("OIDC token exchange failed: {err}");
            return Ok(sso_error_redirect());
        }
    };

    if let Some(admin_email) = config.auth.sso.admin_email.as_deref() {
        let matches = identity
            .email
            .as_deref()
            .is_some_and(|email| email.trim().eq_ignore_ascii_case(admin_email.trim()));
        if !matches {
            tracing::warn!("OIDC sign-in rejected: email does not match admin_email");
            return Ok(sso_error_redirect());
        }
    }
    if !config.auth.sso.allowed_email_domains.is_empty() {
        let domain_allowed = identity.email.as_deref().is_some_and(|email| {
            email
                .rsplit_once('@')
                .map(|(_, domain)| domain.trim())
                .is_some_and(|domain| {
                    config
                        .auth
                        .sso
                        .allowed_email_domains
                        .iter()
                        .any(|allowed| domain.eq_ignore_ascii_case(allowed.trim()))
                })
        });
        if !domain_allowed {
            tracing::warn!("OIDC sign-in rejected: email domain is not allowed");
            return Ok(sso_error_redirect());
        }
    }

    let username = identity.email.unwrap_or(identity.username);
    let cookie = create_session_cookie(&state, username).await?;
    let target = sanitize_return_to(flow.redirect_to);
    Ok(redirect_response(&target, StatusCode::SEE_OTHER, Some(cookie)))
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = cookie_value(&headers, SESSION_COOKIE) {
        let _ = state.store.delete_session(&hash_token(&token)).await;
    }
    let clear = format!("{SESSION_COOKIE}=; HttpOnly; Path=/; SameSite=Lax; Max-Age=0");
    (
        [(header::SET_COOKIE, clear)],
        StatusCode::NO_CONTENT,
    )
        .into_response()
}




async fn serve_ui(State(state): State<AppState>, request: Request) -> Response {
    let path = request.uri().path().to_string();
    if path.starts_with("/api") || path.starts_with("/audio") {
        return ApiError::not_found("not found").into_response();
    }
    let Some(dir) = state.web_dir.as_ref() else {
        return ApiError::not_found("not found").into_response();
    };
    let has_extension = std::path::Path::new(&path).extension().is_some();
    if has_extension {
        let response = ServeDir::new(dir)
            .oneshot(request)
            .await
            .unwrap_or_else(|never| match never {});
        return response.map(Body::new);
    }
    let response = ServeDir::new(dir)
        .fallback(ServeFile::new(dir.join("index.html")))
        .oneshot(request)
        .await
        .unwrap_or_else(|never| match never {});
    response.map(Body::new)
}

#[derive(Deserialize, Default)]
struct EndpointModelsRequest {
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    endpoint_id: Option<String>,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
}

fn is_http_url(raw: &str) -> bool {
    url::Url::parse(raw)
        .map(|parsed| matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some())
        .unwrap_or(false)
}

async fn endpoint_models(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<EndpointModelsRequest>,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    let config = state.config.read().unwrap().clone();
    let mut base_url = body.base_url.unwrap_or_default().trim().to_string();
    let mut api_key = body
        .api_key
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty());
    if let Some(id) = body
        .endpoint_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        if let Some(endpoint) = config.endpoints.iter().find(|endpoint| endpoint.id == id) {
            if base_url.is_empty() {
                base_url = endpoint.base_url.clone();
            }
            if api_key.is_none() {
                api_key = endpoint
                    .api_key
                    .clone()
                    .filter(|key| !key.trim().is_empty());
            }
        }
    }
    if base_url.is_empty() {
        match body.target.as_deref() {
            Some("llm") => {
                base_url = config.llm.base_url.clone();
                if api_key.is_none() {
                    api_key = config
                        .llm
                        .api_key
                        .clone()
                        .filter(|key| !key.trim().is_empty());
                }
            }
            Some("transcribe") => {
                base_url = config.transcribe.base_url.clone();
                if api_key.is_none() {
                    api_key = config
                        .transcribe
                        .api_key
                        .clone()
                        .filter(|key| !key.trim().is_empty());
                }
            }
            Some(other) => {
                return Err(ApiError::bad_request(format!("unknown target: {other}")));
            }
            None => {
                return Err(ApiError::bad_request(
                    "endpoint_id, base_url, or target is required",
                ));
            }
        }
    }
    if !is_http_url(&base_url) {
        return Err(ApiError::bad_request(
            "base_url must be an http or https URL",
        ));
    }
    let models = state
        .model_lister
        .list_models(&base_url, api_key.as_deref())
        .await
        .map_err(|message| ApiError::new(StatusCode::BAD_GATEWAY, message))?;
    Ok(Json(json!({"models": models})))
}

async fn search_podcasts(
    State(state): State<AppState>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    let query = query_param(query.as_deref(), "q")
        .unwrap_or_default()
        .trim()
        .to_string();
    let results = state
        .catalog
        .search(&query)
        .await
        .map_err(|message| ApiError::new(StatusCode::BAD_GATEWAY, message))?;
    Ok(Json(json!({"query": query, "results": results})))
}

async fn list_feeds(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    let feeds = state.store.list_feeds().await?;
    let mut summaries = Vec::with_capacity(feeds.len());
    for feed in feeds {
        summaries.push(feed_summary_json(&state, &feed).await?);
    }
    Ok(Json(json!({"feeds": summaries})))
}

#[derive(Deserialize)]
struct CreateFeedRequest {
    rss_url: String,
}

async fn create_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateFeedRequest>,
) -> Result<Response, ApiError> {
    authorize_api(&state, &headers).await?;
    let (feed, created) = add_feed(&state, &body.rss_url).await?;
    let summary = feed_summary_json(&state, &feed).await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(summary)).into_response())
}

async fn delete_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    authorize_api(&state, &headers).await?;
    if state.store.delete_feed(id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("feed not found"))
    }
}

async fn refresh_feed_route(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    let feed = refresh_feed(&state, id).await?;
    Ok(Json(feed_summary_json(&state, &feed).await?))
}

async fn list_episodes(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    if state.store.get_feed(id).await?.is_none() {
        return Err(ApiError::not_found("feed not found"));
    }
    let episodes = state.store.list_episodes(id).await?;
    let views: Vec<Value> = episodes.iter().map(episode_view_json).collect();
    Ok(Json(json!({"episodes": views})))
}

#[derive(Deserialize, Default)]
struct CreateFeedTokenRequest {
    #[serde(default)]
    label: Option<String>,
}

async fn create_feed_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<CreateFeedTokenRequest>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    authorize_api(&state, &headers).await?;
    let feed = state
        .store
        .get_feed(id)
        .await?
        .ok_or_else(|| ApiError::not_found("feed not found"))?;
    let token = generate_token();
    let now = state.clock.now();
    let token_id = state
        .store
        .create_feed_token(&NewFeedToken {
            feed_id: Some(feed.id),
            token_hash: hash_token(&token),
            label: body.label.clone(),
            created_at: now,
        })
        .await?;
    let base = state.config.read().unwrap().base_url.trim_end_matches('/').to_string();
    let feed_url = format!("{base}/feeds/{}/rss.xml?token={token}", feed.uuid);
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": token_id,
            "label": body.label,
            "token": token,
            "feed_url": feed_url,
        })),
    ))
}

async fn revoke_feed_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    authorize_api(&state, &headers).await?;
    if state.store.revoke_feed_token(id, state.clock.now()).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("feed token not found"))
    }
}

#[derive(Deserialize)]
struct PatchEpisodeRequest {
    whitelisted: bool,
}

async fn patch_episode(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<PatchEpisodeRequest>,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    let episode = state
        .store
        .get_episode(id)
        .await?
        .ok_or_else(|| ApiError::not_found("episode not found"))?;
    let now = state.clock.now();
    state
        .store
        .set_whitelisted(episode.id, body.whitelisted)
        .await?;
    if body.whitelisted {
        if episode.processed_audio_path.is_none() {
            state
                .store
                .enqueue_job(episode.id, DEFAULT_MAX_ATTEMPTS, now)
                .await?;
        }
    } else {
        state
            .store
            .cancel_active_job_for_episode(episode.id, now)
            .await?;
    }
    let updated = state
        .store
        .get_episode(episode.id)
        .await?
        .ok_or_else(|| ApiError::not_found("episode not found"))?;
    Ok(Json(episode_view_json(&updated)))
}

async fn process_episode(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    authorize_api(&state, &headers).await?;
    let episode = state
        .store
        .get_episode(id)
        .await?
        .ok_or_else(|| ApiError::not_found("episode not found"))?;
    let job = state
        .store
        .enqueue_job(episode.id, DEFAULT_MAX_ATTEMPTS, state.clock.now())
        .await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(job_view_json(&job, Some(&episode.title))),
    ))
}

async fn list_jobs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    let jobs = state.store.list_jobs(100).await?;
    let mut views = Vec::with_capacity(jobs.len());
    for job in jobs {
        let title = state
            .store
            .get_episode(job.episode_id)
            .await?
            .map(|episode| episode.title);
        views.push(job_view_json(&job, title.as_deref()));
    }
    Ok(Json(json!({"jobs": views})))
}

async fn cancel_job_route(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    let job = state
        .store
        .get_job(&id)
        .await?
        .ok_or_else(|| ApiError::not_found("job not found"))?;
    state.store.cancel_job(&id, state.clock.now()).await?;
    let updated = state
        .store
        .get_job(&id)
        .await?
        .ok_or_else(|| ApiError::not_found("job not found"))?;
    let title = state
        .store
        .get_episode(job.episode_id)
        .await?
        .map(|episode| episode.title);
    Ok(Json(job_view_json(&updated, title.as_deref())))
}

async fn config_locked_fields(state: &AppState, patch: Option<&str>) -> Vec<String> {
    match Config::load(patch, &state.env) {
        Ok((_, locked)) => locked,
        Err(_) => Vec::new(),
    }
}

async fn get_config(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    let patch = state.store.get_setting("config").await?;
    let locked = config_locked_fields(&state, patch.as_deref()).await;
    let config = state.config.read().unwrap().redacted_json();
    Ok(Json(json!({"config": config, "locked": locked})))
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


fn preserve_endpoint_secrets(previous: &Value, merged: &mut Value) {
    let Some(incoming) = merged.get_mut("endpoints").and_then(Value::as_array_mut) else {
        return;
    };
    let previous_endpoints = previous.get("endpoints").and_then(Value::as_array);
    for endpoint in incoming {
        let Some(object) = endpoint.as_object_mut() else {
            continue;
        };
        let Some(id) = object.get("id").and_then(Value::as_str) else {
            continue;
        };
        let needs_key = matches!(object.get("api_key"), None | Some(Value::Null));
        if !needs_key {
            continue;
        }
        let Some(existing_key) = previous_endpoints
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
            })
            .and_then(|item| item.get("api_key"))
            .cloned()
        else {
            continue;
        };
        object.insert("api_key".to_string(), existing_key);
    }
}

async fn put_config(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(patch): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    authorize_api(&state, &headers).await?;
    if !patch.is_object() {
        return Err(ApiError::bad_request("config patch must be an object"));
    }
    let existing_raw = state.store.get_setting("config").await?;
    let existing_value: Option<Value> = existing_raw
        .as_deref()
        .and_then(|raw| serde_json::from_str(raw).ok())
        .filter(Value::is_object);
    let mut merged: Value = existing_value.clone().unwrap_or_else(|| json!({}));
    merge_json(&mut merged, patch);
    if let Some(previous) = existing_value.as_ref() {
        preserve_endpoint_secrets(previous, &mut merged);
    }
    let merged_str = serde_json::to_string(&merged)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let (config, locked) = Config::load(Some(&merged_str), &state.env)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    state.store.set_setting("config", &merged_str).await?;
    *state.config.write().unwrap() = config.clone();
    Ok(Json(json!({
        "config": config.redacted_json(),
        "locked": locked,
    })))
}

async fn rss_route(
    State(state): State<AppState>,
    Path(uuid): Path<String>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Result<Response, ApiError> {
    let feed = state
        .store
        .get_feed_by_uuid(&uuid)
        .await?
        .ok_or_else(|| ApiError::not_found("feed not found"))?;
    authorize_feed(&state, &headers, query.as_deref(), feed.id).await?;
    let config = state.config.read().unwrap().clone();
    let episodes = state.store.list_episodes(feed.id).await?;
    let excludes = feed.title_exclude.clone().unwrap_or_default();
    let mut render_episodes = Vec::new();
    for episode in &episodes {
        let include = if config.processing.include_unprocessed {
            episode.whitelisted || !is_title_excluded(&excludes, &episode.title)
        } else {
            episode.whitelisted
        };
        if !include {
            continue;
        }
        let enclosure_length = match &episode.processed_audio_path {
            Some(path) => tokio::fs::metadata(path)
                .await
                .map(|meta| meta.len())
                .unwrap_or(0),
            None => 0,
        };
        render_episodes.push(RenderEpisode {
            uuid: episode.uuid.clone(),
            guid: episode.guid.clone(),
            title: episode.title.clone(),
            description: episode.description.clone(),
            release_date: episode.release_date,
            duration_secs: episode
                .processed_duration_secs
                .or(episode.duration_secs),
            image_url: episode.image_url.clone().or_else(|| feed.image_url.clone()),
            enclosure_url: format!(
                "{}/audio/{}.mp3",
                config.base_url.trim_end_matches('/'),
                episode.uuid
            ),
            enclosure_length,
        });
    }
    let render_feed = RenderFeed {
        uuid: feed.uuid.clone(),
        title: feed.title.clone(),
        description: feed.description.clone(),
        author: feed.author.clone(),
        image_url: feed.image_url.clone(),
        language: feed.language.clone(),
        last_changed_at: feed.last_changed_at,
    };
    let xml = render_feed_xml(&config.base_url, &render_feed, &render_episodes);
    let etag = format!("\"{}\"", render_feed_etag(&xml));
    let last_modified = feed
        .last_changed_at
        .format("%a, %d %b %Y %H:%M:%S GMT")
        .to_string();

    if let Some(header_value) = headers.get(header::IF_NONE_MATCH) {
        if let Ok(raw) = header_value.to_str() {
            if raw.split(',').any(|part| part.trim() == etag) {
                return Response::builder()
                    .status(StatusCode::NOT_MODIFIED)
                    .header(header::ETAG, etag)
                    .header(header::LAST_MODIFIED, last_modified)
                    .body(Body::empty())
                    .map_err(|e| ApiError::internal(e.to_string()));
            }
        }
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")
        .header(header::ETAG, etag)
        .header(header::LAST_MODIFIED, last_modified)
        .body(Body::from(xml))
        .map_err(|e| ApiError::internal(e.to_string()))
}

async fn audio_route(
    State(state): State<AppState>,
    Path(file): Path<String>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
    request: Request,
) -> Result<Response, ApiError> {
    let uuid = file
        .strip_suffix(".mp3")
        .ok_or_else(|| ApiError::not_found("audio not found"))?;
    let episode = state
        .store
        .get_episode_by_uuid(uuid)
        .await?
        .ok_or_else(|| ApiError::not_found("audio not found"))?;
    authorize_feed(&state, &headers, query.as_deref(), episode.feed_id).await?;
    let config = state.config.read().unwrap().clone();

    if let Some(path) = episode.processed_audio_path.as_deref() {
        if tokio::fs::metadata(path).await.is_ok() {
            let service = ServeFile::new(path);
            let response = service
                .oneshot(request)
                .await
                .unwrap_or_else(|never| match never {});
            let mut response = response.map(Body::new);
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                header::HeaderValue::from_static("audio/mpeg"),
            );
            return Ok(response);
        }
    }

    if !episode.whitelisted && config.processing.include_unprocessed {
        return Ok(Redirect::temporary(&episode.download_url).into_response());
    }
    Err(ApiError::not_found("audio not ready"))
}

#[cfg(test)]
mod tests {
    use super::sanitize_return_to;

    #[test]
    fn return_to_only_allows_safe_relative_paths() {
        assert_eq!(sanitize_return_to(None), "/");
        assert_eq!(sanitize_return_to(Some("/feeds/1?x=1".to_string())), "/feeds/1?x=1");
        assert_eq!(sanitize_return_to(Some("//evil.example".to_string())), "/");
        assert_eq!(sanitize_return_to(Some("https://evil.example".to_string())), "/");
        assert_eq!(sanitize_return_to(Some("feeds/1".to_string())), "/");
        assert_eq!(sanitize_return_to(Some("/a\\b".to_string())), "/");
        assert_eq!(sanitize_return_to(Some("/a\r\nb".to_string())), "/");
    }
}
