//! "Sign in with AgentSkillsPro".
//!
//! The server runs AgentSkillsPro's device flow on the browser's behalf: it
//! starts a login, shows the person a code to approve at
//! console.agentskillspro.com, polls until they do, then asks
//! `GET /v1/auth/session` who approved it and **immediately revokes** the
//! key, so this instance never holds an AgentSkillsPro credential.

use super::Identity;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;
use std::net::SocketAddr;

const BROWSER_COOKIE: &str = "skillsarena_asp_login";

fn asp_enabled(state: &AppState) -> ApiResult<()> {
    if state.cfg.providers.iter().any(|p| p == "agentskillspro") {
        Ok(())
    } else {
        Err(ApiError::not_found("AgentSkillsPro sign-in"))
    }
}

#[derive(Deserialize)]
struct Started {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default = "five")]
    interval: i64,
    #[serde(default = "ten_min")]
    expires_in: i64,
}
fn five() -> i64 {
    5
}
fn ten_min() -> i64 {
    600
}

/// `POST /v1/auth/asp/start` — begin; returns the code to show.
pub async fn start(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    asp_enabled(&state)?;
    let ip = super::client_ip(state.cfg.trust_proxy, &headers, Some(peer));
    if !state.limiter.check(
        &format!("asp:start:{ip}"),
        10,
        std::time::Duration::from_secs(600),
    ) {
        return Err(ApiError::too_many(
            "too many sign-in attempts; wait a few minutes",
        ));
    }
    let resp = state
        .http
        .post(format!("{}/v1/auth/device/start", state.cfg.asp.url))
        .json(&json!({"client": "skillsarena"}))
        .send()
        .await
        .map_err(|e| ApiError::unavailable(format!("couldn't reach AgentSkillsPro: {e}")))?;
    if resp.status() == StatusCode::TOO_MANY_REQUESTS {
        return Err(ApiError::too_many(
            "AgentSkillsPro is rate-limiting sign-ins from this server; try again shortly",
        ));
    }
    if !resp.status().is_success() {
        return Err(ApiError::unavailable(format!(
            "AgentSkillsPro returned {}",
            resp.status()
        )));
    }
    let s: Started = resp
        .json()
        .await
        .map_err(|e| ApiError::unavailable(format!("unexpected reply from AgentSkillsPro: {e}")))?;

    let browser = db::secret("asb");
    let id = db::id("asl");
    sqlx::query("DELETE FROM asp_logins WHERE expires_at < $1")
        .bind(db::now())
        .execute(&state.db)
        .await?;
    sqlx::query("INSERT INTO asp_logins (id, browser_hash, device_code, created_at, expires_at) VALUES ($1, $2, $3, $4, $5)")
        .bind(&id)
        .bind(db::hash_secret(&browser))
        .bind(&s.device_code)
        .bind(db::now())
        .bind(db::in_secs(s.expires_in))
        .execute(&state.db)
        .await?;
    let secure = state.cfg.secure_cookies();
    let mut h = HeaderMap::new();
    h.insert(
        header::SET_COOKIE,
        super::set_cookie(BROWSER_COOKIE, &browser, s.expires_in, secure)
            .parse()
            .map_err(ApiError::internal)?,
    );
    Ok((h, Json(json!({"login_id": id, "user_code": s.user_code, "verification_uri": s.verification_uri, "interval": s.interval, "expires_in": s.expires_in}))).into_response())
}

#[derive(Deserialize)]
pub struct PollBody {
    login_id: String,
}

/// `POST /v1/auth/asp/poll` — 200 with a session once approved; 428 pending;
/// 429 slow down; 403 denied; 410 expired (the same codes as the CLI protocol).
pub async fn poll(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PollBody>,
) -> ApiResult<Response> {
    asp_enabled(&state)?;
    let browser = super::cookie(&headers, BROWSER_COOKIE)
        .ok_or_else(|| ApiError::new(StatusCode::GONE, "expired", "start the sign-in again"))?;
    let row: Option<(String, String, String)> = sqlx::query_as(
        "SELECT browser_hash, device_code, expires_at FROM asp_logins WHERE id = $1",
    )
    .bind(&body.login_id)
    .fetch_optional(&state.db)
    .await?;
    let Some((bh, device_code, expires)) = row else {
        return Err(ApiError::new(
            StatusCode::GONE,
            "expired",
            "start the sign-in again",
        ));
    };
    // Bound to the browser that started it: a leaked login id is useless.
    if !db::secrets_equal(&bh, &db::hash_secret(&browser)) || expires < db::now() {
        return Err(ApiError::new(
            StatusCode::GONE,
            "expired",
            "start the sign-in again",
        ));
    }

    let resp = state
        .http
        .post(format!("{}/v1/auth/device/poll", state.cfg.asp.url))
        .json(&json!({"device_code": device_code}))
        .send()
        .await
        .map_err(|e| ApiError::unavailable(format!("couldn't reach AgentSkillsPro: {e}")))?;
    match resp.status().as_u16() {
        200 => {}
        428 => {
            return Ok((
                StatusCode::PRECONDITION_REQUIRED,
                Json(json!({"status": "authorization_pending"})),
            )
                .into_response());
        }
        429 => {
            return Ok((
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"status": "slow_down"})),
            )
                .into_response());
        }
        403 => {
            sqlx::query("DELETE FROM asp_logins WHERE id = $1")
                .bind(&body.login_id)
                .execute(&state.db)
                .await?;
            return Ok((StatusCode::FORBIDDEN, Json(json!({"status": "denied"}))).into_response());
        }
        410 => {
            sqlx::query("DELETE FROM asp_logins WHERE id = $1")
                .bind(&body.login_id)
                .execute(&state.db)
                .await?;
            return Ok((StatusCode::GONE, Json(json!({"status": "expired"}))).into_response());
        }
        other => {
            return Err(ApiError::unavailable(format!(
                "AgentSkillsPro returned {other}"
            )));
        }
    }
    sqlx::query("DELETE FROM asp_logins WHERE id = $1")
        .bind(&body.login_id)
        .execute(&state.db)
        .await?;
    let granted: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| ApiError::unavailable(e.to_string()))?;
    let key = granted["token"]
        .as_str()
        .ok_or_else(|| ApiError::unavailable("AgentSkillsPro granted no token"))?
        .to_string();

    let who = identify(&state, &key).await;
    // Whatever happened, don't keep the key.
    if let Ok((_, Some(key_id), ..)) = &who {
        let _ = state
            .http
            .delete(format!("{}/v1/auth/keys/{key_id}", state.cfg.asp.url))
            .bearer_auth(&key)
            .send()
            .await;
    }
    let (workspace, _, user_id, email) = who?;

    if !state.cfg.asp.allowed_workspaces.is_empty()
        && !state.cfg.asp.allowed_workspaces.contains(&workspace)
    {
        return Err(ApiError::forbidden(
            "your AgentSkillsPro workspace isn't allowed on this arena",
        ));
    }
    // With a user id (AgentSkillsPro reports who approved the key) each person
    // gets their own account; without one, the workspace is the identity.
    let subject = user_id
        .clone()
        .unwrap_or_else(|| format!("workspace:{workspace}"));
    let user = super::provision(
        &state,
        &Identity {
            provider: "agentskillspro",
            issuer: state.cfg.asp.url.clone(),
            subject,
            email: email.clone(),
            name: None,
            preferred_username: if email.is_none() {
                Some(format!("asp-{}", workspace.trim_start_matches("ws_")))
            } else {
                None
            },
        },
    )
    .await?;
    let cookie = super::start_session(&state, &user).await?;
    let mut h = HeaderMap::new();
    h.insert(
        header::SET_COOKIE,
        cookie.parse().map_err(ApiError::internal)?,
    );
    h.append(
        header::SET_COOKIE,
        super::set_cookie(BROWSER_COOKIE, "", 0, state.cfg.secure_cookies())
            .parse()
            .map_err(ApiError::internal)?,
    );
    Ok((h, Json(json!({"status": "granted"}))).into_response())
}

/// `(workspace_id, key_id, user_id, email)` for a fresh AgentSkillsPro key.
async fn identify(
    state: &AppState,
    key: &str,
) -> ApiResult<(String, Option<String>, Option<String>, Option<String>)> {
    let resp = state
        .http
        .get(format!("{}/v1/auth/session", state.cfg.asp.url))
        .bearer_auth(key)
        .send()
        .await
        .map_err(|e| ApiError::unavailable(format!("couldn't reach AgentSkillsPro: {e}")))?;
    if !resp.status().is_success() {
        return Err(ApiError::unavailable(format!(
            "AgentSkillsPro session check returned {}",
            resp.status()
        )));
    }
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| ApiError::unavailable(e.to_string()))?;
    let ws = v["workspace_id"]
        .as_str()
        .ok_or_else(|| ApiError::unavailable("AgentSkillsPro sent no workspace"))?
        .to_string();
    let s = |k: &str| v[k].as_str().map(str::to_string).filter(|s| !s.is_empty());
    Ok((ws, s("session_id"), s("user_id"), s("email")))
}
