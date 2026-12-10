//! Session and API-key endpoints.

use super::{Caller, Principal};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;

/// `GET /v1/auth/session` — who am I. Same shape as AgentSkillsPro's, plus
/// the handle and role.
pub async fn session(
    State(state): State<AppState>,
    caller: Caller,
) -> ApiResult<Json<serde_json::Value>> {
    Ok(Json(json!({
        "user_id": caller.user_id,
        "handle": caller.handle,
        "email": caller.email,
        "role": caller.role,
        "principal": caller.principal,
        "session_id": caller.session_id,
        "workspace_id": db::instance_id(&state.db).await?,
    })))
}

/// `POST /v1/auth/logout` — end this session, or revoke this API key.
pub async fn logout(State(state): State<AppState>, caller: Caller) -> ApiResult<Response> {
    match caller.principal {
        Principal::Solo => Err(ApiError::bad_request("solo mode has no login")),
        Principal::Session => {
            sqlx::query("DELETE FROM sessions WHERE id = $1")
                .bind(&caller.session_id)
                .execute(&state.db)
                .await?;
            let secure = state.cfg.secure_cookies();
            let mut h = HeaderMap::new();
            h.insert(
                header::SET_COOKIE,
                super::set_cookie(super::session_cookie_name(secure), "", 0, secure)
                    .parse()
                    .map_err(ApiError::internal)?,
            );
            Ok((h, Json(json!({"status": "signed_out"}))).into_response())
        }
        Principal::ApiKey => {
            sqlx::query("UPDATE api_keys SET revoked_at = $1 WHERE id = $2")
                .bind(db::now())
                .bind(&caller.session_id)
                .execute(&state.db)
                .await?;
            Ok(Json(json!({"status": "revoked"})).into_response())
        }
    }
}

/// `GET /v1/auth/keys`
pub async fn list_keys(
    State(state): State<AppState>,
    caller: Caller,
) -> ApiResult<Json<serde_json::Value>> {
    let rows = sqlx::query("SELECT id, name, created_at, last_used_at FROM api_keys WHERE user_id = $1 AND revoked_at IS NULL ORDER BY created_at DESC")
        .bind(&caller.user_id)
        .fetch_all(&state.db)
        .await?;
    let keys: Vec<_> = rows
        .iter()
        .map(|r| json!({"id": r.get::<String, _>("id"), "name": r.get::<String, _>("name"), "created_at": r.get::<String, _>("created_at"), "last_used_at": r.get::<Option<String>, _>("last_used_at")}))
        .collect();
    Ok(Json(json!({"keys": keys})))
}

#[derive(Deserialize)]
pub struct NewKey {
    name: String,
}

/// `POST /v1/auth/keys` — for CI. The token is in this response only.
pub async fn create_key(
    State(state): State<AppState>,
    caller: Caller,
    Json(body): Json<NewKey>,
) -> ApiResult<Json<serde_json::Value>> {
    let name = body.name.trim();
    if name.is_empty() || name.len() > 64 {
        return Err(ApiError::bad_request("name the key (1–64 characters)"));
    }
    let (id, token) = super::device::create_key(&state, &caller.user_id, name).await?;
    Ok(Json(json!({"id": id, "token": token})))
}

/// `DELETE /v1/auth/keys/:id`
pub async fn revoke_key(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let n = sqlx::query(
        "UPDATE api_keys SET revoked_at = $1 WHERE id = $2 AND user_id = $3 AND revoked_at IS NULL",
    )
    .bind(db::now())
    .bind(&id)
    .bind(&caller.user_id)
    .execute(&state.db)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("key"));
    }
    db::audit(
        &state.db,
        Some(&caller.user_id),
        "api_key.revoked",
        Some(&id),
        None,
    )
    .await;
    Ok(Json(json!({"status": "revoked"})))
}
