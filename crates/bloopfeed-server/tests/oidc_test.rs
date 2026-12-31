use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, RwLock};

use async_trait::async_trait;
use axum::body::Body;
use axum::extract::{Form, State as AxumState};
use axum::http::{header, Request, StatusCode};
use axum::response::Json;
use axum::routing::{get, post};
use axum::Router;
use chrono::{DateTime, Duration, TimeZone, Utc};
use bloopfeed_core::config::Config;
use bloopfeed_server::catalog::{CatalogPodcast, PodcastCatalog};
use bloopfeed_server::models::ModelLister;
use bloopfeed_server::{build_router, AppState, Clock, FeedFetcher, FetchedFeed};
use bloopfeed_store::Store;
use openidconnect::core::{
    CoreIdToken, CoreIdTokenClaims, CoreJsonWebKeySet, CoreJwsSigningAlgorithm,
    CoreRsaPrivateSigningKey,
};
use openidconnect::{
    AccessToken, Audience, EmptyAdditionalClaims, EndUserEmail, EndUserUsername, IssuerUrl,
    JsonWebKeyId, Nonce, PrivateSigningKey, StandardClaims, SubjectIdentifier,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tower::ServiceExt;

const CLIENT_ID: &str = "bloopfeed-client";
const CLIENT_SECRET: &str = "bloopfeed-secret";
const KEY_ID: &str = "test-key";

// Test-only RSA key for the mock OIDC provider. Never use outside tests.
const TEST_RSA_PEM: &str = concat!(
    "-----BEGIN RSA PRIVATE KEY-----\n",
    "MIIEogIBAAKCAQEAqN485IYhHMzlqXobU+O+y4ogLw1kil7FjFYHCB7UdMpF4gnY\n",
    "WNHXSWafCLcxyAuNvPSR6vuCK8U93cLuKOMUNrq5AxpeB+QceBehkyI+8A+SML+F\n",
    "rOUFvDMC9dzPqx2ShGMX9to68wesdX2vnwaMIj2xbpTSIxenvT1LayKLKx8pPZDu\n",
    "OUQOrtp6oYaz+PH/M/2WHZ/3NsGT0WttQknpsvBhReFgQjOA+kjxV+KSKhVw5ZYQ\n",
    "OwqiNu9JWJmsCJ/MbELHdlx0J9vGQUWMrd/Tzx50+9nEKhc83zhGmehnQKKQvyGs\n",
    "KbUj5dwsZxcn18/8CrhaHa20TmsCRxVKYbYbVQIDAQABAoIBABN41OKxCL5ubgkV\n",
    "2HLa7xQ/UCi8zZwbA4KEJPltvKfe7yH6aqULRVzkZXA215muo2Bnfy/uYnszmkep\n",
    "A5dZX+pTq6PM9YzJY/MBHpN9vm4mDYBrhTmDix7BbxT0qkmb9lonpwrC7Us61ksR\n",
    "/B9FPQFxxbTvmi+Lub7bg4fOCugk1rEmfO75/O84KS06AFWW6xFumLQts/1pof1t\n",
    "NaAppuNzp1kwQLqJj1azUnlRWagGRgyJGPg9Da/hvC/hqzSpCNK+zHhSVEbLyBbO\n",
    "vcg1BmKzcpkiPVhMhjxAq43WFKVqs4saWWGljyJjdnrJ7L3lpgyy/wv2yA2GnpUf\n",
    "Bt6CIEECgYEA29axN0qsg1r/XCWgjQXr8JhOtlzZE2OVVd9v+TAtKuYIiPiHIiSk\n",
    "kQwymTR8dtlQ0ceR2QC1CgUAdYzbwo+h6wb65TwRsxie+TDvLaFqkq7Te00o0EmF\n",
    "PTLmKZ9hgcUfiPkSMMoqo2HsHwQ+ioZNxosPCS3+mLLH1Vz3udKiP9ECgYEAxKUz\n",
    "C+CAlFTedZmAIgRtY9yib95e4qKkN3kSjhMnLWbRuxKXZDL1R8uUSfTb/uGFpNCa\n",
    "6ZKujhor7+RXMoggSC64NXTncZUc7X84CEtWk5+JS/snkdsnk5UvzbEhWqRsEFnU\n",
    "qDDuCWjZxDSo3Y2XWW3gABwZ4lA9pVFzPLKuaEUCgYBTbl9DRKvEDjzrk7wiySSJ\n",
    "4sO8ofAgU6LRPEMapxX9Od/zW56tboqmIaLyUeEKmd76Pmszl/kdHFjYQ+UDKc+h\n",
    "irydUvbEqYtrtw6Omrv/fynzmYzrv3s5hp+jHEG9JjqZmS02JwOXjgo2mz3BBMdv\n",
    "mkbSjQoamX8NkoLRmwbIgQKBgFT73CK+5HK2dum17BVHeosU2DKmlLU3eubqcSVr\n",
    "i5voeq1xbHIGP9DGX5DSvJzblClVag2VsdCB6Qkk0rZo9CKd5khb/IYu3jCZsXqM\n",
    "LJ9h7DElGsXDQ8hZSi6H5ZVJx9YNLIV/l/ADG1HbPDt7rLQecxc5DcqryOiAWeAa\n",
    "jJtNAoGAP39fXURhPm2qQGxdkuCy+WixaswxebS0z2hpVYhYtfCai7ehSIAcXrwH\n",
    "KMT1DSr+8e3JNTo8Dxrkw/Nih4Gm9WQnk8eGAB21pVCkplpRjRSehqKvsCmQYzbr\n",
    "4m0XE4CpTH2tl6q3M2aFDF0ZqMLw1esjIyp2Px7THGnPOei0wsM=\n",
    "-----END RSA PRIVATE KEY-----\n",
);


#[derive(Clone)]
struct TestClock {
    now: Arc<Mutex<DateTime<Utc>>>,
}

impl TestClock {
    fn new() -> Self {
        Self {
            now: Arc::new(Mutex::new(ts(0))),
        }
    }
}

impl Clock for TestClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().unwrap()
    }
}

struct NoopFetcher;

struct EmptyCatalog;

struct NoopModelLister;

#[async_trait]
impl ModelLister for NoopModelLister {
    async fn list_models(
        &self,
        _base_url: &str,
        _api_key: Option<&str>,
    ) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl PodcastCatalog for EmptyCatalog {
    async fn search(&self, _query: &str) -> Result<Vec<CatalogPodcast>, String> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl FeedFetcher for NoopFetcher {
    async fn fetch(
        &self,
        _url: &str,
        _etag: Option<&str>,
        _last_modified: Option<&str>,
    ) -> Result<FetchedFeed, String> {
        Err("not used in OIDC tests".to_string())
    }
}

fn ts(secs: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(1_700_000_000 + secs, 0).unwrap()
}

#[derive(Clone)]
struct TokenIssue {
    nonce: String,
    subject: String,
    email: Option<String>,
    preferred_username: Option<String>,
}

#[derive(Debug, Clone)]
struct TokenRequest {
    code: String,
    code_verifier: Option<String>,
    redirect_uri: Option<String>,
}

#[derive(Clone)]
struct MockState {
    issuer: String,
    jwks: Value,
    signing_key: Arc<CoreRsaPrivateSigningKey>,
    issue: Arc<Mutex<Option<TokenIssue>>>,
    token_requests: Arc<Mutex<Vec<TokenRequest>>>,
}

struct MockProvider {
    issuer: String,
    state: MockState,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for MockProvider {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

impl MockProvider {
    async fn start() -> Self {
        let signing_key = Arc::new(
            CoreRsaPrivateSigningKey::from_pem(
                TEST_RSA_PEM,
                Some(JsonWebKeyId::new(KEY_ID.to_string())),
            )
            .unwrap(),
        );
        let jwks = serde_json::to_value(CoreJsonWebKeySet::new(vec![
            signing_key.as_verification_key(),
        ]))
        .unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let issuer = format!("http://{addr}");
        let state = MockState {
            issuer: issuer.clone(),
            jwks,
            signing_key,
            issue: Arc::new(Mutex::new(None)),
            token_requests: Arc::new(Mutex::new(Vec::new())),
        };
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/jwks", get(jwks_route))
            .route("/token", post(token))
            .with_state(state.clone());
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self {
            issuer,
            state,
            handle,
        }
    }

    fn issuer(&self) -> &str {
        &self.issuer
    }

    fn set_issue(&self, issue: TokenIssue) {
        *self.state.issue.lock().unwrap() = Some(issue);
    }

    fn token_requests(&self) -> Vec<TokenRequest> {
        self.state.token_requests.lock().unwrap().clone()
    }
}

async fn discovery(AxumState(mock): AxumState<MockState>) -> Json<Value> {
    Json(json!({
        "issuer": mock.issuer,
        "authorization_endpoint": format!("{}/authorize", mock.issuer),
        "token_endpoint": format!("{}/token", mock.issuer),
        "jwks_uri": format!("{}/jwks", mock.issuer),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
    }))
}

async fn jwks_route(AxumState(mock): AxumState<MockState>) -> Json<Value> {
    Json(mock.jwks.clone())
}

async fn token(
    AxumState(mock): AxumState<MockState>,
    Form(params): Form<HashMap<String, String>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    mock.token_requests.lock().unwrap().push(TokenRequest {
        code: params.get("code").cloned().unwrap_or_default(),
        code_verifier: params.get("code_verifier").cloned(),
        redirect_uri: params.get("redirect_uri").cloned(),
    });
    let issue = mock.issue.lock().unwrap().clone().ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "invalid_request", "error_description": "no token issue configured"})),
        )
    })?;

    let access_token = AccessToken::new("test-access-token".to_string());
    let mut standard = StandardClaims::new(SubjectIdentifier::new(issue.subject));
    if let Some(email) = issue.email {
        standard = standard.set_email(Some(EndUserEmail::new(email)));
    }
    if let Some(username) = issue.preferred_username {
        standard = standard.set_preferred_username(Some(EndUserUsername::new(username)));
    }
    let claims = CoreIdTokenClaims::new(
        IssuerUrl::new(mock.issuer.clone()).unwrap(),
        vec![Audience::new(CLIENT_ID.to_string())],
        Utc::now() + Duration::seconds(300),
        Utc::now(),
        standard,
        EmptyAdditionalClaims {},
    )
    .set_nonce(Some(Nonce::new(issue.nonce)));
    let id_token = CoreIdToken::new(
        claims,
        mock.signing_key.as_ref(),
        CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
        Some(&access_token),
        None,
    )
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;

    Ok(Json(json!({
        "access_token": "test-access-token",
        "token_type": "Bearer",
        "expires_in": 300,
        "id_token": id_token.to_string(),
    })))
}

struct OidcHarness {
    app: Router,
    #[allow(dead_code)]
    state: AppState,
    #[allow(dead_code)]
    clock: TestClock,
}

async fn harness_with(adjust: impl FnOnce(&mut Config)) -> (OidcHarness, MockProvider) {
    let mock = MockProvider::start().await;
    let mut config = Config::default();
    config.auth.required = true;
    config.auth.local_login_enabled = false;
    config.auth.sso.enabled = true;
    config.auth.sso.issuer_url = mock.issuer().to_string();
    config.auth.sso.client_id = CLIENT_ID.to_string();
    config.auth.sso.client_secret = Some(CLIENT_SECRET.to_string());
    adjust(&mut config);
    let store = Store::connect_in_memory().await.unwrap();
    let clock = TestClock::new();
    let state = AppState {
        store,
        config: Arc::new(RwLock::new(config)),
        env: BTreeMap::new(),
        feed_fetcher: Arc::new(NoopFetcher),
        catalog: Arc::new(EmptyCatalog),
        model_lister: Arc::new(NoopModelLister),
        web_dir: None,
        clock: Arc::new(clock.clone()),
    };
    let app = build_router(state.clone());
    (
        OidcHarness {
            app,
            state,
            clock,
        },
        mock,
    )
}

async fn harness() -> (OidcHarness, MockProvider) {
    harness_with(|_| {}).await
}

fn json_request(method: &str, uri: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap()
}

async fn send(app: &Router, req: Request<Body>) -> axum::response::Response {
    app.clone().oneshot(req).await.unwrap()
}

async fn json_body(resp: axum::response::Response) -> Value {
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn start_login(h: &OidcHarness, query: &str) -> url::Url {
    let resp = send(
        &h.app,
        Request::builder()
            .uri(format!("/api/auth/oidc/login{query}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::FOUND);
    assert_eq!(
        resp.headers()
            .get(header::CACHE_CONTROL)
            .unwrap()
            .to_str()
            .unwrap(),
        "no-store"
    );
    let location = resp
        .headers()
        .get(header::LOCATION)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    url::Url::parse(&location).unwrap()
}

async fn callback(h: &OidcHarness, query: &str) -> axum::response::Response {
    send(
        &h.app,
        Request::builder()
            .uri(format!("/api/auth/oidc/callback{query}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await
}

fn assert_sso_error_redirect(resp: &axum::response::Response) {
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp.headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        "/login?sso_error=1"
    );
    assert!(resp.headers().get(header::SET_COOKIE).is_none());
}

#[tokio::test]
async fn me_advertises_sso_and_login_rejects_local_login() {
    let (h, _mock) = harness().await;
    let resp = send(
        &h.app,
        Request::builder().uri("/api/me").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let body = json_body(resp).await;
    assert_eq!(body["authenticated"], false);
    assert_eq!(body["username"], Value::Null);
    assert_eq!(body["auth_required"], true);
    assert_eq!(body["local_login_enabled"], false);
    assert_eq!(body["sso"]["enabled"], true);
    assert_eq!(body["sso"]["login_url"], "/api/auth/oidc/login");
    assert_eq!(body["sso"]["button_label"], "Sign in with SSO");

    let login = send(
        &h.app,
        json_request(
            "POST",
            "/api/login",
            json!({"username": "admin", "password": "secret"}),
        ),
    )
    .await;
    assert_eq!(login.status(), StatusCode::FORBIDDEN);
    assert!(login.headers().get(header::SET_COOKIE).is_none());
    let body = json_body(login).await;
    assert!(body["error"].as_str().unwrap().contains("local login"));
}

#[tokio::test]
async fn oidc_login_redirects_to_provider_and_stores_flow() {
    let (h, mock) = harness().await;
    let auth_url = start_login(&h, "").await;
    assert_eq!(auth_url.origin().ascii_serialization(), mock.issuer());
    assert_eq!(auth_url.path(), "/authorize");
    let params: HashMap<String, String> = auth_url.query_pairs().into_owned().collect();
    assert_eq!(params.get("client_id").map(String::as_str), Some(CLIENT_ID));
    assert_eq!(
        params.get("redirect_uri").map(String::as_str),
        Some("http://localhost:8080/api/auth/oidc/callback")
    );
    assert_eq!(params.get("response_type").map(String::as_str), Some("code"));
    assert!(params.get("code_challenge").is_some_and(|c| !c.is_empty()));
    assert!(params.get("state").is_some_and(|s| !s.is_empty()));
    assert!(params.get("nonce").is_some_and(|n| !n.is_empty()));
    let scopes: Vec<&str> = params["scope"].split(' ').collect();
    assert!(scopes.contains(&"openid"));
    assert!(scopes.contains(&"profile"));
    assert!(scopes.contains(&"email"));

    // The stored state is single use and accepts a callback.
    let state = params["state"].clone();
    let nonce = params["nonce"].clone();
    mock.set_issue(TokenIssue {
        nonce,
        subject: "sub-1".to_string(),
        email: Some("alice@example.com".to_string()),
        preferred_username: Some("alice".to_string()),
    });
    let resp = callback(&h, &format!("?code=test-code&state={state}")).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers().get(header::LOCATION).unwrap(), "/");
}

#[tokio::test]
async fn callback_happy_path_sets_session_and_serves_me() {
    let (h, mock) = harness().await;
    let auth_url = start_login(&h, "").await;
    let params: HashMap<String, String> = auth_url.query_pairs().into_owned().collect();
    let state = params["state"].clone();
    let nonce = params["nonce"].clone();

    mock.set_issue(TokenIssue {
        nonce,
        subject: "sub-123".to_string(),
        email: Some("alice@example.com".to_string()),
        preferred_username: Some("alice".to_string()),
    });
    let resp = callback(&h, &format!("?code=test-code&state={state}")).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers().get(header::LOCATION).unwrap(), "/");
    let set_cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(set_cookie.starts_with("bloopfeed_session="));
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("Path=/"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains(&format!("Max-Age={}", 30 * 24 * 3600)));
    let cookie = set_cookie.split(';').next().unwrap().to_string();

    let requests = mock.token_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].code, "test-code");
    assert!(requests[0]
        .code_verifier
        .as_deref()
        .is_some_and(|v| v.len() >= 43));
    assert_eq!(
        requests[0].redirect_uri.as_deref(),
        Some("http://localhost:8080/api/auth/oidc/callback")
    );

    let me = send(
        &h.app,
        Request::builder()
            .uri("/api/me")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(me.status(), StatusCode::OK);
    let body = json_body(me).await;
    assert_eq!(body["authenticated"], true);
    assert_eq!(body["username"], "alice@example.com");

    // The state cannot be used twice.
    let reused = callback(&h, &format!("?code=test-code&state={state}")).await;
    assert_sso_error_redirect(&reused);
}

#[tokio::test]
async fn callback_with_unknown_state_or_provider_error_fails() {
    let (h, _mock) = harness().await;
    let unknown = callback(&h, "?code=test-code&state=unknown").await;
    assert_sso_error_redirect(&unknown);

    let auth_url = start_login(&h, "").await;
    let params: HashMap<String, String> = auth_url.query_pairs().into_owned().collect();
    let state = params["state"].clone();
    let error = callback(&h, &format!("?error=access_denied&state={state}")).await;
    assert_sso_error_redirect(&error);

    let missing_code = callback(&h, &format!("?state={state}")).await;
    assert_sso_error_redirect(&missing_code);
}

#[tokio::test]
async fn callback_rejects_disallowed_email_domain() {
    let (h, mock) = harness_with(|config| {
        config.auth.sso.allowed_email_domains = vec!["example.com".to_string()];
    })
    .await;
    let auth_url = start_login(&h, "").await;
    let params: HashMap<String, String> = auth_url.query_pairs().into_owned().collect();
    let state = params["state"].clone();
    let nonce = params["nonce"].clone();
    mock.set_issue(TokenIssue {
        nonce,
        subject: "sub-1".to_string(),
        email: Some("alice@other.com".to_string()),
        preferred_username: Some("alice".to_string()),
    });
    let resp = callback(&h, &format!("?code=test-code&state={state}")).await;
    assert_sso_error_redirect(&resp);
}

#[tokio::test]
async fn callback_rejects_admin_email_mismatch() {
    let (h, mock) = harness_with(|config| {
        config.auth.sso.allowed_email_domains = vec!["example.com".to_string()];
        config.auth.sso.admin_email = Some("boss@example.com".to_string());
    })
    .await;
    let auth_url = start_login(&h, "").await;
    let params: HashMap<String, String> = auth_url.query_pairs().into_owned().collect();
    let state = params["state"].clone();
    let nonce = params["nonce"].clone();
    mock.set_issue(TokenIssue {
        nonce,
        subject: "sub-1".to_string(),
        email: Some("Alice@Example.com".to_string()),
        preferred_username: Some("alice".to_string()),
    });
    let resp = callback(&h, &format!("?code=test-code&state={state}")).await;
    assert_sso_error_redirect(&resp);
}

#[tokio::test]
async fn callback_accepts_matching_admin_email_case_insensitively() {
    let (h, mock) = harness_with(|config| {
        config.auth.sso.allowed_email_domains = vec!["example.com".to_string()];
        config.auth.sso.admin_email = Some("Boss@Example.com".to_string());
    })
    .await;
    let auth_url = start_login(&h, "").await;
    let params: HashMap<String, String> = auth_url.query_pairs().into_owned().collect();
    let state = params["state"].clone();
    let nonce = params["nonce"].clone();
    mock.set_issue(TokenIssue {
        nonce,
        subject: "sub-1".to_string(),
        email: Some("boss@example.com".to_string()),
        preferred_username: None,
    });
    let resp = callback(&h, &format!("?code=test-code&state={state}")).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers().get(header::LOCATION).unwrap(), "/");
    assert!(resp.headers().get(header::SET_COOKIE).is_some());
}

#[tokio::test]
async fn callback_redirects_to_sanitized_return_to() {
    let (h, mock) = harness().await;
    let auth_url = start_login(&h, "?return_to=/feeds/42?x=1").await;
    let params: HashMap<String, String> = auth_url.query_pairs().into_owned().collect();
    let state = params["state"].clone();
    let nonce = params["nonce"].clone();
    mock.set_issue(TokenIssue {
        nonce,
        subject: "sub-1".to_string(),
        email: Some("alice@example.com".to_string()),
        preferred_username: None,
    });
    let resp = callback(&h, &format!("?code=test-code&state={state}")).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp.headers().get(header::LOCATION).unwrap().to_str().unwrap(),
        "/feeds/42?x=1"
    );

    let auth_url = start_login(&h, "?return_to=//evil.example").await;
    let params: HashMap<String, String> = auth_url.query_pairs().into_owned().collect();
    let state = params["state"].clone();
    let nonce = params["nonce"].clone();
    mock.set_issue(TokenIssue {
        nonce,
        subject: "sub-1".to_string(),
        email: Some("alice@example.com".to_string()),
        preferred_username: None,
    });
    let resp = callback(&h, &format!("?code=test-code&state={state}")).await;
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(resp.headers().get(header::LOCATION).unwrap(), "/");
}

#[tokio::test]
async fn oidc_routes_return_404_when_sso_disabled() {
    let (h, _mock) = harness_with(|config| {
        config.auth.sso.enabled = false;
        config.auth.local_login_enabled = true;
        config.auth.required = false;
    })
    .await;
    let login = send(
        &h.app,
        Request::builder()
            .uri("/api/auth/oidc/login")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(login.status(), StatusCode::NOT_FOUND);
    assert!(json_body(login).await["error"].as_str().is_some());

    let callback = callback(&h, "?code=x&state=y").await;
    assert_eq!(callback.status(), StatusCode::NOT_FOUND);
}
