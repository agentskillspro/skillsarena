//! Company SSO over OpenID Connect (Okta, Entra ID, Google Workspace,
//! Keycloak, Auth0, …): authorization code flow with PKCE and a nonce.
//!
//! Ported from the AgentSkillsPro API's SSO module. Checks: discovery issuer
//! matches the configured one, asymmetric signature with the issuer's JWKS
//! (refetched once for an unknown key), `iss`, `aud`/`azp`, `exp`/`nbf`/`iat`,
//! our nonce, and a verified email.

use super::Identity;
use crate::config::OidcConfig;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Redirect, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const ALLOWED_ALGS: &[Algorithm] = &[
    Algorithm::RS256,
    Algorithm::RS384,
    Algorithm::RS512,
    Algorithm::PS256,
    Algorithm::ES256,
    Algorithm::ES384,
];
const LEEWAY_SECS: u64 = 60;
const LOGIN_TTL_SECS: i64 = 600;
const DISCOVERY_TTL: Duration = Duration::from_secs(3600);
const JWKS_TTL: Duration = Duration::from_secs(3600);
const JWKS_MIN_REFRESH: Duration = Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
pub enum OidcError {
    #[error("identity provider: {0}")]
    Provider(String),
    #[error("ID token rejected: {0}")]
    Token(String),
    #[error("{0}")]
    NotAllowed(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Discovery {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub jwks_uri: String,
    #[serde(default)]
    pub token_endpoint_auth_methods_supported: Vec<String>,
}

/// HTTP client and caches.
pub struct Oidc {
    http: reqwest::Client,
    discovery: Mutex<HashMap<String, (Instant, Discovery)>>,
    jwks: Mutex<HashMap<String, (Instant, JwkSet)>>,
}

impl Default for Oidc {
    fn default() -> Self {
        Self {
            // No redirects: an IdP endpoint that redirects is misconfigured,
            // and following it would let it point us anywhere.
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(concat!("skillsarena/", env!("CARGO_PKG_VERSION")))
                .build()
                .expect("static client config"),
            discovery: Mutex::new(HashMap::new()),
            jwks: Mutex::new(HashMap::new()),
        }
    }
}

/// IdP URLs must be https (http only for localhost, for tests and dev IdPs).
pub fn check_idp_url(u: &str) -> Result<(), String> {
    let url = url::Url::parse(u).map_err(|e| e.to_string())?;
    let local = matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "::1" | "[::1]")
    );
    if url.scheme() == "https" || (url.scheme() == "http" && local) {
        Ok(())
    } else {
        Err("identity provider URLs must be https".into())
    }
}

impl Oidc {
    pub async fn discover(&self, issuer: &str) -> Result<Discovery, OidcError> {
        let issuer = issuer.trim_end_matches('/');
        if let Some((at, d)) = self.discovery.lock().unwrap().get(issuer)
            && at.elapsed() < DISCOVERY_TTL
        {
            return Ok(d.clone());
        }
        check_idp_url(issuer).map_err(OidcError::Provider)?;
        let url = format!("{issuer}/.well-known/openid-configuration");
        let d: Discovery = self
            .http
            .get(&url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| OidcError::Provider(format!("discovery {url}: {e}")))?
            .json()
            .await
            .map_err(|e| OidcError::Provider(format!("discovery {url}: {e}")))?;
        if d.issuer.trim_end_matches('/') != issuer {
            return Err(OidcError::Provider(format!(
                "discovery issuer {} doesn't match the configured {issuer}",
                d.issuer
            )));
        }
        for endpoint in [&d.authorization_endpoint, &d.token_endpoint, &d.jwks_uri] {
            check_idp_url(endpoint).map_err(|e| OidcError::Provider(format!("{endpoint}: {e}")))?;
        }
        self.discovery
            .lock()
            .unwrap()
            .insert(issuer.to_string(), (Instant::now(), d.clone()));
        Ok(d)
    }

    pub async fn jwks(&self, jwks_uri: &str, refresh: bool) -> Result<JwkSet, OidcError> {
        if let Some((at, set)) = self.jwks.lock().unwrap().get(jwks_uri) {
            let fresh = at.elapsed() < JWKS_TTL;
            let throttled = at.elapsed() < JWKS_MIN_REFRESH;
            if (fresh && !refresh) || throttled {
                return Ok(set.clone());
            }
        }
        let set: JwkSet = self
            .http
            .get(jwks_uri)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| OidcError::Provider(format!("jwks: {e}")))?
            .json()
            .await
            .map_err(|e| OidcError::Provider(format!("jwks: {e}")))?;
        self.jwks
            .lock()
            .unwrap()
            .insert(jwks_uri.to_string(), (Instant::now(), set.clone()));
        Ok(set)
    }

    pub async fn exchange_code(
        &self,
        disc: &Discovery,
        cfg: &OidcConfig,
        code: &str,
        verifier: &str,
        redirect_uri: &str,
    ) -> Result<String, OidcError> {
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("code_verifier", verifier),
        ];
        // client_secret_basic is the spec default; use post only when that's all the IdP lists.
        let methods = &disc.token_endpoint_auth_methods_supported;
        let use_post = !methods.is_empty()
            && !methods.iter().any(|m| m == "client_secret_basic")
            && methods.iter().any(|m| m == "client_secret_post");
        let mut req = self.http.post(&disc.token_endpoint);
        if use_post {
            form.push(("client_id", &cfg.client_id));
            form.push(("client_secret", &cfg.client_secret));
        } else {
            req = req.basic_auth(
                form_encode(&cfg.client_id),
                Some(form_encode(&cfg.client_secret)),
            );
        }
        #[derive(Deserialize)]
        struct TokenResponse {
            id_token: Option<String>,
        }
        let resp = req
            .form(&form)
            .send()
            .await
            .map_err(|e| OidcError::Provider(format!("token endpoint: {e}")))?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(OidcError::Provider(format!(
                "token endpoint returned {status}: {}",
                body.chars().take(300).collect::<String>()
            )));
        }
        resp.json::<TokenResponse>()
            .await
            .map_err(|e| OidcError::Provider(format!("token response: {e}")))?
            .id_token
            .ok_or_else(|| OidcError::Provider("the token response has no id_token".into()))
    }

    pub async fn verify(
        &self,
        disc: &Discovery,
        cfg: &OidcConfig,
        id_token: &str,
        nonce_hash: &str,
    ) -> Result<Verified, OidcError> {
        let keys = self.jwks(&disc.jwks_uri, false).await?;
        match validate_id_token(id_token, &keys, cfg, nonce_hash, now_secs()) {
            Err(OidcError::Token(e)) if e.starts_with("no key") => {
                let keys = self.jwks(&disc.jwks_uri, true).await?;
                validate_id_token(id_token, &keys, cfg, nonce_hash, now_secs())
            }
            other => other,
        }
    }
}

/// RFC 6749 §2.3.1: client credentials in HTTP Basic are form-urlencoded first.
fn form_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

/// Who the IdP says signed in.
#[derive(Debug, Clone, PartialEq)]
pub struct Verified {
    pub subject: String,
    pub email: String,
    pub name: Option<String>,
    pub preferred_username: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: Option<serde_json::Value>,
    #[serde(default)]
    nonce: Option<String>,
    #[serde(default)]
    iat: Option<u64>,
    #[serde(default)]
    azp: Option<String>,
    #[serde(default)]
    aud: Option<serde_json::Value>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    preferred_username: Option<String>,
}

pub fn nonce_hash(nonce: &str) -> String {
    db::hash_secret(nonce)
}

pub fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Validate an ID token (pure; `now` injectable for tests).
pub fn validate_id_token(
    token: &str,
    keys: &JwkSet,
    cfg: &OidcConfig,
    expected_nonce_hash: &str,
    now: u64,
) -> Result<Verified, OidcError> {
    let header =
        jsonwebtoken::decode_header(token).map_err(|e| OidcError::Token(format!("header: {e}")))?;
    if !ALLOWED_ALGS.contains(&header.alg) {
        return Err(OidcError::Token(format!(
            "algorithm {:?} not allowed",
            header.alg
        )));
    }
    let jwk = match &header.kid {
        Some(kid) => keys.find(kid),
        None if keys.keys.len() == 1 => keys.keys.first(),
        None => None,
    }
    .ok_or_else(|| OidcError::Token(format!("no key for kid {:?}", header.kid)))?;
    let key = DecodingKey::from_jwk(jwk).map_err(|e| OidcError::Token(format!("key: {e}")))?;

    let mut validation = Validation::new(header.alg);
    let iss = cfg.issuer.trim_end_matches('/');
    validation.set_issuer(&[iss, &format!("{iss}/")]);
    validation.set_audience(&[&cfg.client_id]);
    validation.leeway = LEEWAY_SECS;
    validation.validate_nbf = true;
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    let c = jsonwebtoken::decode::<Claims>(token, &key, &validation)
        .map_err(|e| OidcError::Token(e.to_string()))?
        .claims;

    if c.iat.is_some_and(|iat| iat > now + LEEWAY_SECS) {
        return Err(OidcError::Token("issued in the future".into()));
    }
    if let Some(serde_json::Value::Array(auds)) = &c.aud
        && auds.len() > 1
        && c.azp.as_deref() != Some(cfg.client_id.as_str())
    {
        return Err(OidcError::Token(
            "multiple audiences without a matching azp".into(),
        ));
    }
    let nonce = c
        .nonce
        .ok_or_else(|| OidcError::Token("missing nonce".into()))?;
    if !db::secrets_equal(&nonce_hash(&nonce), expected_nonce_hash) {
        return Err(OidcError::Token("nonce mismatch".into()));
    }
    let email = c
        .email
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| e.contains('@') && !e.starts_with('@') && !e.ends_with('@'))
        .ok_or_else(|| {
            OidcError::NotAllowed(
                "the identity provider sent no email (request the `email` scope)".into(),
            )
        })?;
    // Some IdPs (Entra ID) omit email_verified; an explicit false is refused
    // unless the operator opted out.
    let verified = match &c.email_verified {
        None => true,
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s == "true",
        Some(_) => false,
    };
    if !verified && !cfg.allow_unverified_email {
        return Err(OidcError::NotAllowed(
            "your email isn't verified at the identity provider".into(),
        ));
    }
    Ok(Verified {
        subject: c.sub,
        email,
        name: c.name,
        preferred_username: c.preferred_username,
    })
}

fn redirect_uri(state: &AppState) -> String {
    format!("{}/v1/auth/oidc/callback", state.cfg.origin())
}

#[derive(Deserialize)]
pub struct StartQuery {
    #[serde(default)]
    next: Option<String>,
}

/// Only same-site paths are allowed as a post-login destination.
fn safe_next(next: Option<String>) -> String {
    match next {
        Some(n) if n.starts_with('/') && !n.starts_with("//") && !n.contains('\\') => n,
        _ => "/".into(),
    }
}

/// `GET /v1/auth/oidc/start` — send the browser to the IdP.
pub async fn start(
    State(state): State<AppState>,
    Query(q): Query<StartQuery>,
) -> ApiResult<Response> {
    let cfg = state
        .cfg
        .oidc
        .as_ref()
        .ok_or_else(|| ApiError::not_found("SSO sign-in"))?;
    let disc = state
        .oidc
        .discover(&cfg.issuer)
        .await
        .map_err(|e| ApiError::unavailable(e.to_string()))?;
    let st = db::secret("st");
    let nonce = db::secret("nn");
    let verifier = db::secret("pk");
    sqlx::query("DELETE FROM oidc_logins WHERE created_at < $1")
        .bind(db::in_secs(-LOGIN_TTL_SECS))
        .execute(&state.db)
        .await?;
    sqlx::query("INSERT INTO oidc_logins (state, nonce_hash, pkce_verifier, redirect_to, created_at) VALUES ($1, $2, $3, $4, $5)")
        .bind(db::hash_secret(&st))
        .bind(nonce_hash(&nonce))
        .bind(&verifier)
        .bind(safe_next(q.next))
        .bind(db::now())
        .execute(&state.db)
        .await?;
    let mut url = url::Url::parse(&disc.authorization_endpoint).map_err(ApiError::internal)?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &cfg.client_id)
        .append_pair("redirect_uri", &redirect_uri(&state))
        .append_pair("scope", &cfg.scopes)
        .append_pair("state", &st)
        .append_pair("nonce", &nonce)
        .append_pair("code_challenge", &pkce_challenge(&verifier))
        .append_pair("code_challenge_method", "S256");
    Ok(Redirect::to(url.as_str()).into_response())
}

#[derive(Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

fn login_error(msg: &str) -> Response {
    let q: String = url::form_urlencoded::byte_serialize(msg.as_bytes()).collect();
    Redirect::to(&format!("/login?error={q}")).into_response()
}

/// `GET /v1/auth/oidc/callback` — finish sign-in, create the account on first visit.
pub async fn callback(State(state): State<AppState>, Query(q): Query<CallbackQuery>) -> Response {
    match finish(&state, q).await {
        Ok((cookie, next)) => {
            let mut headers = HeaderMap::new();
            headers.insert(header::SET_COOKIE, cookie.parse().expect("cookie is ASCII"));
            (headers, Redirect::to(&next)).into_response()
        }
        Err(e) => {
            tracing::warn!(error = %e.message, "SSO sign-in failed");
            login_error(&e.message)
        }
    }
}

async fn finish(state: &AppState, q: CallbackQuery) -> ApiResult<(String, String)> {
    if let Some(e) = q.error {
        return Err(ApiError::bad_request(format!(
            "the identity provider said: {}",
            q.error_description.unwrap_or(e)
        )));
    }
    let cfg = state
        .cfg
        .oidc
        .as_ref()
        .ok_or_else(|| ApiError::not_found("SSO sign-in"))?;
    let (code, st) = q
        .code
        .zip(q.state)
        .ok_or_else(|| ApiError::bad_request("the sign-in response is incomplete"))?;
    // Single use: delete as we read.
    let row: Option<(String, String, String, String)> = sqlx::query_as("SELECT nonce_hash, pkce_verifier, redirect_to, created_at FROM oidc_logins WHERE state = $1")
        .bind(db::hash_secret(&st))
        .fetch_optional(&state.db)
        .await?;
    sqlx::query("DELETE FROM oidc_logins WHERE state = $1")
        .bind(db::hash_secret(&st))
        .execute(&state.db)
        .await?;
    let (nonce_h, verifier, next, created) = row.ok_or_else(|| {
        ApiError::bad_request("this sign-in link expired or was already used; try again")
    })?;
    if created < db::in_secs(-LOGIN_TTL_SECS) {
        return Err(ApiError::bad_request(
            "the sign-in took too long; try again",
        ));
    }
    let disc = state
        .oidc
        .discover(&cfg.issuer)
        .await
        .map_err(|e| ApiError::unavailable(e.to_string()))?;
    let id_token = state
        .oidc
        .exchange_code(&disc, cfg, &code, &verifier, &redirect_uri(state))
        .await
        .map_err(|e| ApiError::unavailable(e.to_string()))?;
    let v = state
        .oidc
        .verify(&disc, cfg, &id_token, &nonce_h)
        .await
        .map_err(|e| match e {
            OidcError::NotAllowed(m) => ApiError::forbidden(m),
            other => ApiError::forbidden(other.to_string()),
        })?;
    let user_id = super::provision(
        state,
        &Identity {
            provider: "oidc",
            issuer: cfg.issuer.clone(),
            subject: v.subject,
            email: Some(v.email),
            name: v.name,
            preferred_username: v.preferred_username,
        },
    )
    .await?;
    let cookie = super::start_session(state, &user_id).await?;
    Ok((cookie, next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_must_be_local() {
        assert_eq!(safe_next(Some("/skills".into())), "/skills");
        assert_eq!(safe_next(Some("//evil.com".into())), "/");
        assert_eq!(safe_next(Some("https://evil.com".into())), "/");
        assert_eq!(safe_next(None), "/");
    }

    #[test]
    fn idp_urls() {
        assert!(check_idp_url("https://login.acme.com").is_ok());
        assert!(check_idp_url("http://localhost:9000").is_ok());
        assert!(check_idp_url("http://idp.acme.com").is_err());
    }

    #[test]
    fn pkce() {
        // RFC 7636 appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
