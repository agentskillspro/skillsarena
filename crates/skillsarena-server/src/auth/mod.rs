//! Who's calling.
//!
//! - **Solo mode:** everyone is the built-in `@local` admin. No login.
//! - **Connected mode:** a browser session cookie (`sas_…`, from OIDC or
//!   AgentSkillsPro sign-in) or a bearer API key (`sak_…`, from
//!   `skillsarena login`). Accounts are created on first sign-in.
//!
//! Cookie-authenticated requests that change state must come from our own
//! origin (CSRF); bearer requests are exempt (browsers don't attach them).

pub mod asp;
pub mod device;
pub mod oidc;
pub mod routes;

use crate::config::AuthMode;
use crate::db::{self, Pool};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::extract::{FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use sqlx::Row;

/// How the caller authenticated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Principal {
    Solo,
    Session,
    ApiKey,
}

/// The authenticated caller.
#[derive(Debug, Clone, Serialize)]
pub struct Caller {
    pub user_id: String,
    pub handle: String,
    pub email: Option<String>,
    pub role: String,
    pub principal: Principal,
    /// Session or API key id.
    pub session_id: Option<String>,
}

impl Caller {
    pub fn is_admin(&self) -> bool {
        self.role == "admin"
    }

    pub fn require_admin(&self) -> ApiResult<()> {
        if self.is_admin() {
            Ok(())
        } else {
            Err(ApiError::forbidden("admins only"))
        }
    }
}

/// The handle of the built-in solo user.
pub const SOLO_HANDLE: &str = "local";

pub fn session_cookie_name(secure: bool) -> &'static str {
    if secure {
        "__Host-skillsarena_session"
    } else {
        "skillsarena_session"
    }
}

pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
}

pub fn set_cookie(name: &str, value: &str, max_age_secs: i64, secure: bool) -> String {
    format!(
        "{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{}",
        if secure { "; Secure" } else { "" }
    )
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let v = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let t = v
        .strip_prefix("Bearer ")
        .or_else(|| v.strip_prefix("bearer "))?;
    Some(t.trim().to_string())
}

async fn user_caller(
    pool: &Pool,
    user_id: &str,
    principal: Principal,
    session_id: Option<String>,
) -> ApiResult<Option<Caller>> {
    let row = sqlx::query("SELECT id, handle, email, role, disabled FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    let Some(row) = row else { return Ok(None) };
    if row.get::<i64, _>("disabled") != 0 {
        return Ok(None);
    }
    Ok(Some(Caller {
        user_id: row.get("id"),
        handle: row.get("handle"),
        email: row.get("email"),
        role: row.get("role"),
        principal,
        session_id,
    }))
}

/// Resolve the caller from a request's headers.
pub async fn resolve(state: &AppState, headers: &HeaderMap) -> ApiResult<Option<Caller>> {
    if state.cfg.auth_mode == AuthMode::Solo {
        let id = state
            .solo_user_id
            .as_deref()
            .ok_or_else(|| ApiError::internal("solo user missing"))?;
        return user_caller(&state.db, id, Principal::Solo, None).await;
    }
    let now = db::now();
    if let Some(token) = bearer(headers) {
        if !token.starts_with("sak_") {
            return Ok(None);
        }
        let row = sqlx::query(
            "SELECT id, user_id FROM api_keys WHERE token_hash = $1 AND revoked_at IS NULL",
        )
        .bind(db::hash_secret(&token))
        .fetch_optional(&state.db)
        .await?;
        let Some(row) = row else { return Ok(None) };
        let key_id: String = row.get("id");
        let _ = sqlx::query("UPDATE api_keys SET last_used_at = $1 WHERE id = $2")
            .bind(&now)
            .bind(&key_id)
            .execute(&state.db)
            .await;
        return user_caller(
            &state.db,
            &row.get::<String, _>("user_id"),
            Principal::ApiKey,
            Some(key_id),
        )
        .await;
    }
    let name = session_cookie_name(state.cfg.secure_cookies());
    if let Some(token) = cookie(headers, name) {
        let row = sqlx::query(
            "SELECT id, user_id FROM sessions WHERE token_hash = $1 AND expires_at > $2",
        )
        .bind(db::hash_secret(&token))
        .bind(&now)
        .fetch_optional(&state.db)
        .await?;
        let Some(row) = row else { return Ok(None) };
        let sid: String = row.get("id");
        // Sliding expiry, written at most every few minutes would be nicer;
        // one UPDATE per request is fine at internal scale.
        let _ = sqlx::query("UPDATE sessions SET last_used_at = $1, expires_at = $2 WHERE id = $3")
            .bind(&now)
            .bind(db::in_secs(state.cfg.session_ttl_days * 86_400))
            .bind(&sid)
            .execute(&state.db)
            .await;
        return user_caller(
            &state.db,
            &row.get::<String, _>("user_id"),
            Principal::Session,
            Some(sid),
        )
        .await;
    }
    Ok(None)
}

/// Is this cookie-authenticated, state-changing request from our own origin?
fn same_origin(state: &AppState, headers: &HeaderMap) -> bool {
    if let Some(site) = headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
        if site == "same-origin" {
            return true;
        }
        if site == "cross-site" || site == "same-site" {
            return false;
        }
    }
    match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        Some(origin) => origin.trim_end_matches('/') == state.cfg.origin(),
        // No Origin and no Sec-Fetch-Site: not a browser form/fetch.
        None => headers.get(header::COOKIE).is_none(),
    }
}

/// Middleware: resolve the caller, enforce CSRF on cookie requests.
pub async fn middleware(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let headers = req.headers().clone();
    let unsafe_method = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let uses_cookie = bearer(&headers).is_none() && state.cfg.auth_mode == AuthMode::Connected;
    if unsafe_method
        && uses_cookie
        && !same_origin(&state, &headers)
        && !req.uri().path().starts_with("/internal/")
    {
        return ApiError::new(StatusCode::FORBIDDEN, "csrf", "cross-site request refused")
            .into_response();
    }
    match resolve(&state, &headers).await {
        Ok(caller) => {
            if let Some(c) = caller {
                req.extensions_mut().insert(c);
            }
            next.run(req).await
        }
        Err(e) => e.into_response(),
    }
}

#[axum::async_trait]
impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Caller>()
            .cloned()
            .ok_or_else(ApiError::unauthorized)
    }
}

/// The caller if signed in.
pub struct MaybeCaller(pub Option<Caller>);

#[axum::async_trait]
impl<S: Send + Sync> FromRequestParts<S> for MaybeCaller {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(MaybeCaller(parts.extensions.get::<Caller>().cloned()))
    }
}

/// An identity an IdP vouched for.
#[derive(Debug, Clone)]
pub struct Identity {
    pub provider: &'static str,
    pub issuer: String,
    pub subject: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub preferred_username: Option<String>,
}

fn email_domain(email: &str) -> Option<String> {
    email.rsplit_once('@').map(|(_, d)| d.to_ascii_lowercase())
}

/// Find or create the account for an identity. Returns the user id.
pub async fn provision(state: &AppState, ident: &Identity) -> ApiResult<String> {
    let pool = &state.db;
    let cfg = &state.cfg;
    let email = ident.email.as_ref().map(|e| e.trim().to_ascii_lowercase());
    if !cfg.allowed_email_domains.is_empty() {
        let ok = email
            .as_deref()
            .and_then(email_domain)
            .is_some_and(|d| cfg.allowed_email_domains.contains(&d));
        if !ok {
            return Err(ApiError::forbidden(format!(
                "this arena is for {} accounts",
                cfg.allowed_email_domains
                    .iter()
                    .map(|d| format!("@{d}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
    }
    let now = db::now();
    let existing: Option<String> = sqlx::query_scalar(
        "SELECT user_id FROM identities WHERE provider = $1 AND issuer = $2 AND subject = $3",
    )
    .bind(ident.provider)
    .bind(&ident.issuer)
    .bind(&ident.subject)
    .fetch_optional(pool)
    .await?;

    let user_id = match existing {
        Some(uid) => uid,
        None => {
            // Same verified email from another provider: the same person.
            let by_email: Option<String> = match &email {
                Some(e) => {
                    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
                        .bind(e)
                        .fetch_optional(pool)
                        .await?
                }
                None => None,
            };
            let uid = match by_email {
                Some(uid) => uid,
                None => {
                    let raw = ident
                        .preferred_username
                        .clone()
                        .or_else(|| email.clone())
                        .unwrap_or_else(|| "user".into());
                    let taken: Vec<String> = sqlx::query_scalar("SELECT handle FROM users")
                        .fetch_all(pool)
                        .await?;
                    let handle = skillsarena_core::name::derive_handle(&raw, |h| {
                        taken.iter().any(|t| t == h)
                    });
                    let admins: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM users WHERE role = 'admin' AND handle <> 'local'",
                    )
                    .fetch_one(pool)
                    .await?;
                    let is_listed = email.as_ref().is_some_and(|e| cfg.admin_emails.contains(e));
                    let first = cfg.admin_emails.is_empty() && admins == 0;
                    if first {
                        tracing::warn!(
                            handle,
                            "no SKILLSARENA_ADMIN_EMAILS set: making the first user an admin"
                        );
                    }
                    let role = if is_listed || first {
                        "admin"
                    } else {
                        "member"
                    };
                    let uid = db::id("usr");
                    sqlx::query("INSERT INTO users (id, handle, email, display_name, role, created_at, last_seen_at) VALUES ($1, $2, $3, $4, $5, $6, $6)")
                        .bind(&uid)
                        .bind(&handle)
                        .bind(&email)
                        .bind(&ident.name)
                        .bind(role)
                        .bind(&now)
                        .execute(pool)
                        .await?;
                    db::audit(
                        pool,
                        Some(&uid),
                        "user.created",
                        Some(&handle),
                        Some(ident.provider),
                    )
                    .await;
                    uid
                }
            };
            sqlx::query("INSERT INTO identities (id, user_id, provider, issuer, subject, email, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7)")
                .bind(db::id("idn"))
                .bind(&uid)
                .bind(ident.provider)
                .bind(&ident.issuer)
                .bind(&ident.subject)
                .bind(&email)
                .bind(&now)
                .execute(pool)
                .await?;
            uid
        }
    };

    let disabled: i64 = sqlx::query_scalar("SELECT disabled FROM users WHERE id = $1")
        .bind(&user_id)
        .fetch_one(pool)
        .await?;
    if disabled != 0 {
        return Err(ApiError::forbidden(
            "this account is disabled; ask an arena admin",
        ));
    }
    sqlx::query("UPDATE users SET last_seen_at = $1 WHERE id = $2")
        .bind(&now)
        .bind(&user_id)
        .execute(pool)
        .await?;
    if let Some(e) = &email
        && cfg.admin_emails.contains(e)
    {
        sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1")
            .bind(&user_id)
            .execute(pool)
            .await?;
    }
    Ok(user_id)
}

/// Start a browser session; returns the `Set-Cookie` value.
pub async fn start_session(state: &AppState, user_id: &str) -> ApiResult<String> {
    let token = db::secret("sas");
    let ttl = state.cfg.session_ttl_days * 86_400;
    sqlx::query("INSERT INTO sessions (id, user_id, token_hash, created_at, expires_at) VALUES ($1, $2, $3, $4, $5)")
        .bind(db::id("ses"))
        .bind(user_id)
        .bind(db::hash_secret(&token))
        .bind(db::now())
        .bind(db::in_secs(ttl))
        .execute(&state.db)
        .await?;
    db::audit(&state.db, Some(user_id), "session.created", None, None).await;
    let secure = state.cfg.secure_cookies();
    Ok(set_cookie(session_cookie_name(secure), &token, ttl, secure))
}

/// Make sure the solo user exists; returns its id.
pub async fn ensure_solo_user(pool: &Pool) -> anyhow::Result<String> {
    if let Some(id) = sqlx::query_scalar::<_, String>("SELECT id FROM users WHERE handle = $1")
        .bind(SOLO_HANDLE)
        .fetch_optional(pool)
        .await?
    {
        return Ok(id);
    }
    let id = db::id("usr");
    let now = db::now();
    sqlx::query("INSERT INTO users (id, handle, display_name, role, created_at, last_seen_at) VALUES ($1, $2, 'You', 'admin', $3, $3)")
        .bind(&id)
        .bind(SOLO_HANDLE)
        .bind(&now)
        .execute(pool)
        .await?;
    sqlx::query("INSERT INTO identities (id, user_id, provider, issuer, subject, created_at) VALUES ($1, $2, 'solo', 'local', 'local', $3)")
        .bind(db::id("idn"))
        .bind(&id)
        .bind(&now)
        .execute(pool)
        .await?;
    Ok(id)
}

/// A tiny fixed-window rate limiter for auth endpoints.
#[derive(Default)]
pub struct RateLimiter {
    windows: dashmap::DashMap<String, (std::time::Instant, u32)>,
}

impl RateLimiter {
    /// Allow `max` hits per `window` for `key`.
    pub fn check(&self, key: &str, max: u32, window: std::time::Duration) -> bool {
        let now = std::time::Instant::now();
        let mut e = self.windows.entry(key.to_string()).or_insert((now, 0));
        if now.duration_since(e.0) > window {
            *e = (now, 0);
        }
        e.1 += 1;
        e.1 <= max
    }
}

/// The client's address for rate limiting: the socket's, or the first
/// `X-Forwarded-For` hop when `SKILLSARENA_TRUST_PROXY` says a proxy you run
/// sets it (otherwise anyone could pick their own address).
pub fn client_ip(
    trust_proxy: bool,
    headers: &HeaderMap,
    peer: Option<std::net::SocketAddr>,
) -> String {
    let forwarded = || {
        headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .map(|s| s.trim().to_string())
    };
    trust_proxy
        .then(forwarded)
        .flatten()
        .or_else(|| peer.map(|p| p.ip().to_string()))
        .unwrap_or_else(|| "unknown".into())
}
