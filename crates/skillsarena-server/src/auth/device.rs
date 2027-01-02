//! `skillsarena login`: the device-code flow, with exactly the same shape as
//! AgentSkillsPro's, so one CLI client logs into either.
//!
//! ```text
//! CLI  POST /v1/auth/device/start  → device_code, user_code, verification_uri
//! you  open <instance>/device, check the code, approve
//! CLI  POST /v1/auth/device/poll   → 428 pending … 200 {token: sak_…}
//! ```

use super::Caller;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::extract::{ConnectInfo, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use rand::RngExt;
use serde::Deserialize;
use serde_json::json;
use std::net::SocketAddr;

const TTL_SECS: i64 = 600;
const INTERVAL_SECS: i64 = 5;
/// No 0/O, 1/I/L: people read these aloud and type them.
const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

fn user_code() -> String {
    let mut rng = rand::rng();
    let raw: String = (0..8)
        .map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char)
        .collect();
    format!("{}-{}", &raw[..4], &raw[4..])
}

/// Case, spaces and hyphens don't matter when typing a code.
pub fn normalize(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_uppercase()
}

#[derive(Deserialize, Default)]
pub struct StartBody {
    #[serde(default)]
    client: Option<String>,
}

/// `POST /v1/auth/device/start`
pub async fn start(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Option<Json<StartBody>>,
) -> ApiResult<Response> {
    if state.cfg.auth_mode == crate::config::AuthMode::Solo {
        return Err(ApiError::bad_request(
            "this arena runs in solo mode: there's no login. Use it directly.",
        ));
    }
    let ip = super::client_ip(state.cfg.trust_proxy, &headers, Some(peer));
    if !state.limiter.check(
        &format!("device:start:{ip}"),
        30,
        std::time::Duration::from_secs(3600),
    ) {
        return Err(ApiError::too_many(
            "too many login attempts from here; wait a while",
        ));
    }
    let client = body
        .and_then(|b| b.0.client)
        .unwrap_or_else(|| "cli".into())
        .chars()
        .take(32)
        .collect::<String>();
    let device_code = db::secret("dc");
    sqlx::query("DELETE FROM device_codes WHERE expires_at < $1")
        .bind(db::in_secs(-3600))
        .execute(&state.db)
        .await?;
    for _ in 0..5 {
        let code = user_code();
        let r = sqlx::query("INSERT INTO device_codes (device_code_hash, user_code, client, status, created_at, expires_at) VALUES ($1, $2, $3, 'pending', $4, $5)")
            .bind(db::hash_secret(&device_code))
            .bind(normalize(&code))
            .bind(&client)
            .bind(db::now())
            .bind(db::in_secs(TTL_SECS))
            .execute(&state.db)
            .await;
        if r.is_ok() {
            return Ok(Json(json!({
                "device_code": device_code,
                "user_code": code,
                "verification_uri": format!("{}/device", state.cfg.origin()),
                "interval": INTERVAL_SECS,
                "expires_in": TTL_SECS,
            }))
            .into_response());
        }
    }
    Err(ApiError::internal("couldn't allocate a device code"))
}

#[derive(Deserialize)]
pub struct PollBody {
    device_code: String,
}

/// `POST /v1/auth/device/poll`
pub async fn poll(
    State(state): State<AppState>,
    Json(body): Json<PollBody>,
) -> ApiResult<Response> {
    let hash = db::hash_secret(&body.device_code);
    let row: Option<(String, Option<String>, String, Option<String>)> =
        sqlx::query_as("SELECT status, user_id, expires_at, last_poll_at FROM device_codes WHERE device_code_hash = $1")
            .bind(&hash)
            .fetch_optional(&state.db)
            .await?;
    let gone = || Ok((StatusCode::GONE, Json(json!({"status": "expired"}))).into_response());
    let Some((status, user_id, expires, last_poll)) = row else {
        return gone();
    };
    if expires < db::now() || status == "consumed" {
        return gone();
    }
    let now = db::now();
    sqlx::query("UPDATE device_codes SET last_poll_at = $1 WHERE device_code_hash = $2")
        .bind(&now)
        .bind(&hash)
        .execute(&state.db)
        .await?;
    if last_poll.is_some_and(|lp| lp > db::in_secs(-(INTERVAL_SECS - 1))) && status == "pending" {
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({"status": "slow_down", "interval": INTERVAL_SECS})),
        )
            .into_response());
    }
    match status.as_str() {
        "pending" => Ok((
            StatusCode::PRECONDITION_REQUIRED,
            Json(json!({"status": "authorization_pending"})),
        )
            .into_response()),
        "denied" => Ok((StatusCode::FORBIDDEN, Json(json!({"status": "denied"}))).into_response()),
        "approved" => {
            let user_id =
                user_id.ok_or_else(|| ApiError::internal("approved code without a user"))?;
            // Consume first so a second poll can't mint another key.
            let n = sqlx::query("UPDATE device_codes SET status = 'consumed' WHERE device_code_hash = $1 AND status = 'approved'")
                .bind(&hash)
                .execute(&state.db)
                .await?
                .rows_affected();
            if n == 0 {
                return gone();
            }
            let (key_id, token) = create_key(&state, &user_id, "skillsarena login").await?;
            sqlx::query("UPDATE device_codes SET api_key_id = $1 WHERE device_code_hash = $2")
                .bind(&key_id)
                .bind(&hash)
                .execute(&state.db)
                .await?;
            let instance = db::instance_id(&state.db).await?;
            Ok(Json(json!({"status": "granted", "token": token, "token_type": "bearer", "workspace_id": instance})).into_response())
        }
        _ => gone(),
    }
}

/// Mint an API key; returns `(id, token)`. The token is shown once.
pub async fn create_key(
    state: &AppState,
    user_id: &str,
    name: &str,
) -> ApiResult<(String, String)> {
    let token = db::secret("sak");
    let id = db::id("key");
    sqlx::query("INSERT INTO api_keys (id, user_id, name, token_hash, created_at) VALUES ($1, $2, $3, $4, $5)")
        .bind(&id)
        .bind(user_id)
        .bind(name)
        .bind(db::hash_secret(&token))
        .bind(db::now())
        .execute(&state.db)
        .await?;
    db::audit(
        &state.db,
        Some(user_id),
        "api_key.created",
        Some(&id),
        Some(name),
    )
    .await;
    Ok((id, token))
}

#[derive(Deserialize)]
pub struct CodeQuery {
    user_code: String,
}

/// `GET /v1/auth/device/pending?user_code=` — what the approval page shows.
pub async fn pending(
    State(state): State<AppState>,
    _caller: Caller,
    Query(q): Query<CodeQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let row: Option<(String, String, String)> = sqlx::query_as("SELECT client, created_at, expires_at FROM device_codes WHERE user_code = $1 AND status = 'pending' AND expires_at > $2")
        .bind(normalize(&q.user_code))
        .bind(db::now())
        .fetch_optional(&state.db)
        .await?;
    let (client, created, expires) =
        row.ok_or_else(|| ApiError::not_found("that code (it may have expired)"))?;
    Ok(Json(
        json!({"client": client, "created_at": created, "expires_at": expires}),
    ))
}

#[derive(Deserialize)]
pub struct DecideBody {
    user_code: String,
    approve: bool,
}

/// `POST /v1/auth/device/approve` — the signed-in person approves (or denies).
pub async fn approve(
    State(state): State<AppState>,
    caller: Caller,
    Json(body): Json<DecideBody>,
) -> ApiResult<Json<serde_json::Value>> {
    let status = if body.approve { "approved" } else { "denied" };
    let n = sqlx::query("UPDATE device_codes SET status = $1, user_id = $2 WHERE user_code = $3 AND status = 'pending' AND expires_at > $4")
        .bind(status)
        .bind(&caller.user_id)
        .bind(normalize(&body.user_code))
        .bind(db::now())
        .execute(&state.db)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("that code (it may have expired)"));
    }
    db::audit(
        &state.db,
        Some(&caller.user_id),
        &format!("device.{status}"),
        None,
        None,
    )
    .await;
    Ok(Json(json!({"status": status})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let c = user_code();
        assert_eq!(c.len(), 9);
        assert_eq!(normalize(" abcd-2345 "), "ABCD2345");
        assert!(
            normalize(&c)
                .chars()
                .all(|ch| ALPHABET.contains(&(ch as u8)))
        );
    }
}
