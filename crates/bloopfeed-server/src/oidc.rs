use std::time::Duration;

use bloopfeed_core::config::SsoConfig;
use openidconnect::core::{
    CoreAuthenticationFlow, CoreClient, CoreProviderMetadata,
};
use openidconnect::{
    AuthorizationCode, ClientId, ClientSecret, CsrfToken, EndpointMaybeSet, EndpointNotSet,
    EndpointSet, IssuerUrl, Nonce, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope,
    TokenResponse,
};
use thiserror::Error;
use url::Url;

type OidcClient = CoreClient<
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

#[derive(Debug, Error)]
pub enum OidcError {
    #[error("invalid SSO configuration: {0}")]
    Config(String),
    #[error("OIDC discovery failed: {0}")]
    Discovery(String),
    #[error("OIDC token request failed: {0}")]
    Token(String),
    #[error("OIDC response did not include an ID token")]
    MissingIdToken,
    #[error("OIDC ID token verification failed: {0}")]
    Claims(String),
}

pub struct AuthorizationStart {
    pub url: Url,
    pub state: String,
    pub nonce: String,
    pub pkce_verifier: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OidcIdentity {
    pub subject: String,
    pub email: Option<String>,
    pub username: String,
}

pub fn redirect_uri(sso: &SsoConfig, base_url: &str) -> Result<RedirectUrl, OidcError> {
    let raw = sso.redirect_url.clone().unwrap_or_else(|| {
        format!(
            "{}/api/auth/oidc/callback",
            base_url.trim_end_matches('/')
        )
    });
    RedirectUrl::new(raw).map_err(|e| OidcError::Config(e.to_string()))
}

fn http_client() -> Result<openidconnect::reqwest::Client, OidcError> {
    openidconnect::reqwest::ClientBuilder::new()
        .redirect(openidconnect::reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| OidcError::Config(e.to_string()))
}

async fn discover_client(sso: &SsoConfig, base_url: &str) -> Result<OidcClient, OidcError> {
    let issuer = IssuerUrl::new(sso.issuer_url.clone()).map_err(|e| OidcError::Config(e.to_string()))?;
    let http = http_client()?;
    let metadata = CoreProviderMetadata::discover_async(issuer, &http)
        .await
        .map_err(|e| OidcError::Discovery(e.to_string()))?;
    Ok(CoreClient::from_provider_metadata(
        metadata,
        ClientId::new(sso.client_id.clone()),
        sso.client_secret.clone().map(ClientSecret::new),
    )
    .set_redirect_uri(redirect_uri(sso, base_url)?))
}

pub async fn start_authorization(
    sso: &SsoConfig,
    base_url: &str,
) -> Result<AuthorizationStart, OidcError> {
    let client = discover_client(sso, base_url).await?;
    let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
    let mut request = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .set_pkce_challenge(pkce_challenge);
    for scope in &sso.scopes {
        if scope != "openid" {
            request = request.add_scope(Scope::new(scope.clone()));
        }
    }
    let (url, state, nonce) = request.url();
    Ok(AuthorizationStart {
        url,
        state: state.secret().clone(),
        nonce: nonce.secret().clone(),
        pkce_verifier: pkce_verifier.secret().clone(),
    })
}

pub async fn exchange_code(
    sso: &SsoConfig,
    base_url: &str,
    code: String,
    nonce: String,
    pkce_verifier: String,
) -> Result<OidcIdentity, OidcError> {
    let client = discover_client(sso, base_url).await?;
    let http = http_client()?;
    let token_response = client
        .exchange_code(AuthorizationCode::new(code))
        .map_err(|e| OidcError::Token(e.to_string()))?
        .set_pkce_verifier(PkceCodeVerifier::new(pkce_verifier))
        .request_async(&http)
        .await
        .map_err(|e| OidcError::Token(e.to_string()))?;
    let id_token = token_response
        .id_token()
        .ok_or(OidcError::MissingIdToken)?;
    let verifier = client.id_token_verifier();
    let expected_nonce = Nonce::new(nonce);
    let claims = id_token
        .claims(&verifier, &expected_nonce)
        .map_err(|e| OidcError::Claims(e.to_string()))?;
    let subject = claims.subject().as_str().to_string();
    let email = claims.email().map(|email| email.as_str().to_string());
    let preferred_username = claims
        .preferred_username()
        .map(|username| username.as_str().to_string());
    let username = preferred_username
        .or_else(|| email.clone())
        .unwrap_or_else(|| subject.clone());
    Ok(OidcIdentity {
        subject,
        email,
        username,
    })
}
