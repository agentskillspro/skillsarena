//! The HTTP API (`/v1`).

pub mod runs;
pub mod skills;

use crate::auth::{self, Caller, MaybeCaller};
use crate::config::AuthMode;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Row;

pub fn router() -> Router<AppState> {
    Router::new()
        // Instance
        .route("/v1/capabilities", get(capabilities))
        .route("/v1/instance", get(instance))
        // Auth
        .route("/v1/auth/session", get(auth::routes::session))
        .route("/v1/auth/logout", post(auth::routes::logout))
        .route(
            "/v1/auth/keys",
            get(auth::routes::list_keys).post(auth::routes::create_key),
        )
        .route("/v1/auth/keys/:id", delete(auth::routes::revoke_key))
        .route("/v1/auth/device/start", post(auth::device::start))
        .route("/v1/auth/device/poll", post(auth::device::poll))
        .route("/v1/auth/device/pending", get(auth::device::pending))
        .route("/v1/auth/device/approve", post(auth::device::approve))
        .route("/v1/auth/oidc/start", get(auth::oidc::start))
        .route("/v1/auth/oidc/callback", get(auth::oidc::callback))
        .route("/v1/auth/asp/start", post(auth::asp::start))
        .route("/v1/auth/asp/poll", post(auth::asp::poll))
        // People
        .route("/v1/me", get(me).patch(update_me))
        .route("/v1/users/:handle", get(user))
        // Play
        .route("/v1/challenges", get(runs::list_challenges))
        .route("/v1/challenges/:pack/:id", get(runs::get_challenge))
        .route("/v1/lint", post(runs::lint))
        .route("/v1/runs", get(runs::my_runs).post(runs::practice))
        .route("/v1/runs/:id", get(runs::get_run))
        .route("/v1/daily", get(runs::daily))
        .route("/v1/daily/submit", post(runs::daily_submit))
        .route("/v1/daily/leaderboard", get(runs::daily_leaderboard))
        .route("/v1/ladder", get(runs::ladder))
        .route("/v1/ladder/submit", post(runs::ladder_submit))
        .route("/v1/leaderboards/:arena", get(runs::rating_leaderboard))
        .route("/v1/coach", get(runs::coach))
        .route("/v1/coach/next", post(runs::coach_next))
        .route("/v1/coach/submit", post(runs::coach_submit))
        .route("/v1/coach/hint", post(runs::coach_hint))
        .route("/v1/coach/end", post(runs::coach_end))
        .route("/v1/live", get(crate::live::overview))
        .route("/v1/live/ws", get(crate::live::ws))
        // Skills
        .route("/v1/skills", get(skills::list).post(skills::publish))
        .route("/v1/skills/:handle/:name", get(skills::get))
        .route(
            "/v1/skills/:handle/:name/showdown",
            post(skills::enter_showdown),
        )
        .route(
            "/v1/skills/:handle/:name/versions/:version/bundle",
            get(skills::bundle_download),
        )
        .route(
            "/v1/skills/:handle/:name/versions/:version/yank",
            post(skills::yank),
        )
        .route("/v1/showdown", get(skills::suites))
        .route("/v1/showdown/:suite", get(skills::suite))
        // Admin
        .route("/v1/admin/overview", get(admin_overview))
        .route("/v1/admin/users", get(admin_users))
        .route("/v1/admin/users/:id", patch(admin_update_user))
        .route("/v1/admin/challenges", get(admin_challenges))
        .route("/v1/admin/challenges/reload", post(admin_reload))
        .route("/v1/admin/showdown/suites", post(admin_create_suite))
        .route("/v1/admin/showdown/suites/:id", patch(admin_update_suite))
}

/// `GET /v1/capabilities` — what this server supports. Same shape as
/// AgentSkillsPro's, so clients feature-detect the same way.
async fn capabilities(State(state): State<AppState>) -> Json<Value> {
    let mut caps = vec!["skillsarena", "play", "publish", "install", "lint"];
    if state.cfg.auth_mode == AuthMode::Connected {
        caps.push("device_login");
    }
    if state.cfg.showdown_enabled {
        caps.push("showdown");
    }
    if state.runners.agent.is_some() {
        caps.push("agent_runner");
    }
    Json(json!({"core": "skillsarena", "version": env!("CARGO_PKG_VERSION"), "capabilities": caps}))
}

/// `GET /v1/instance` — what the web app needs to render.
async fn instance(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
) -> ApiResult<Json<Value>> {
    let mut providers = Vec::new();
    if state.cfg.auth_mode == AuthMode::Connected {
        if let Some(o) = &state.cfg.oidc {
            providers.push(
                json!({"id": "oidc", "label": o.button_label, "start": "/v1/auth/oidc/start"}),
            );
        }
        if state.cfg.providers.iter().any(|p| p == "agentskillspro") {
            providers.push(json!({"id": "agentskillspro", "label": "Sign in with AgentSkillsPro"}));
        }
    }
    let admin = caller.as_ref().is_some_and(|c| c.is_admin());
    Ok(Json(json!({
        "name": state.cfg.instance_name,
        "version": env!("CARGO_PKG_VERSION"),
        "auth_mode": state.cfg.auth_mode,
        "providers": providers,
        "signed_in": caller.is_some(),
        "runners": {
            "llm": state.runners.llm.as_ref().map(|r| r.profile()),
            "agent": state.runners.agent.as_ref().map(|r| r.profile()),
            "judge": state.runners.judge.as_ref().map(|j| j.model_id()),
        },
        "ready": state.runners.llm.is_some() || state.runners.agent.is_some(),
        "notes": if admin { json!(*state.runner_notes) } else { json!([]) },
        "showdown_enabled": state.cfg.showdown_enabled,
        "live_minutes": state.cfg.live_minutes,
        "daily_attempts": state.cfg.daily_attempts,
    })))
}

async fn profile(state: &AppState, user_id: &str) -> ApiResult<Value> {
    let u = sqlx::query("SELECT id, handle, email, display_name, role, handle_locked, created_at FROM users WHERE id = $1").bind(user_id).fetch_one(&state.db).await?;
    let mut ratings = serde_json::Map::new();
    for arena in ["ladder", "live"] {
        let r = crate::ratings::get(&state.db, "user", user_id, arena).await?;
        let tier = skillsarena_core::elo::tier(r.rating as i32);
        ratings.insert(arena.into(), json!({"rating": r.rating, "games": r.games, "peak": r.peak, "tier": {"name": tier.name, "color": tier.color}}));
    }
    let xp: Option<i64> =
        sqlx::query_scalar("SELECT CAST(SUM(xp) AS BIGINT) FROM coach_sessions WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&state.db)
            .await?;
    let stats = sqlx::query("SELECT COUNT(*) AS runs, MAX(points) AS best, COUNT(DISTINCT challenge_id) AS challenges FROM runs WHERE user_id = $1 AND outcome = 'scored' AND kind <> 'showdown'")
        .bind(user_id)
        .fetch_one(&state.db)
        .await?;
    let skills = sqlx::query("SELECT name, description, latest_version, visibility FROM skills WHERE owner_id = $1 ORDER BY updated_at DESC").bind(user_id).fetch_all(&state.db).await?;
    let handle: String = u.get("handle");
    Ok(json!({
        "id": u.get::<String, _>("id"),
        "handle": handle,
        "email": u.get::<Option<String>, _>("email"),
        "display_name": u.get::<Option<String>, _>("display_name"),
        "role": u.get::<String, _>("role"),
        "handle_locked": u.get::<i64, _>("handle_locked") != 0,
        "joined": u.get::<String, _>("created_at"),
        "ratings": ratings,
        "xp": xp.unwrap_or(0),
        "stats": {"scored_runs": stats.get::<i64, _>("runs"), "best_points": stats.get::<Option<i64>, _>("best"), "challenges": stats.get::<i64, _>("challenges")},
        "skills": skills.iter().map(|s| json!({
            "ref": format!("@{}/{}", handle, s.get::<String, _>("name")), "name": s.get::<String, _>("name"), "description": s.get::<String, _>("description"),
            "version": s.get::<Option<String>, _>("latest_version"), "visibility": s.get::<String, _>("visibility"),
        })).collect::<Vec<_>>(),
    }))
}

/// `GET /v1/me`
async fn me(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    let mut p = profile(&state, &caller.user_id).await?;
    p["principal"] = json!(caller.principal);
    Ok(Json(p))
}

#[derive(Deserialize)]
struct MeUpdate {
    handle: Option<String>,
    display_name: Option<String>,
}

/// `PATCH /v1/me` — change display name, or handle until the first publish.
async fn update_me(
    State(state): State<AppState>,
    caller: Caller,
    Json(b): Json<MeUpdate>,
) -> ApiResult<Json<Value>> {
    if let Some(h) = b.handle {
        if state.cfg.auth_mode == AuthMode::Solo {
            return Err(ApiError::bad_request("the solo user is always @local"));
        }
        let locked: i64 = sqlx::query_scalar("SELECT handle_locked FROM users WHERE id = $1")
            .bind(&caller.user_id)
            .fetch_one(&state.db)
            .await?;
        if locked != 0 && h != caller.handle {
            return Err(ApiError::conflict(
                "your handle is part of your published skills' names, so it can't change any more",
            ));
        }
        skillsarena_core::name::validate_handle(&h)
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
        let r = sqlx::query("UPDATE users SET handle = $1 WHERE id = $2")
            .bind(&h)
            .bind(&caller.user_id)
            .execute(&state.db)
            .await;
        if r.is_err() {
            return Err(ApiError::conflict(format!("@{h} is taken")));
        }
    }
    if let Some(d) = b.display_name {
        let d = d.trim().chars().take(80).collect::<String>();
        sqlx::query("UPDATE users SET display_name = $1 WHERE id = $2")
            .bind(if d.is_empty() { None } else { Some(d) })
            .bind(&caller.user_id)
            .execute(&state.db)
            .await?;
    }
    Ok(Json(profile(&state, &caller.user_id).await?))
}

/// `GET /v1/users/:handle`
async fn user(
    State(state): State<AppState>,
    caller: Caller,
    Path(handle): Path<String>,
) -> ApiResult<Json<Value>> {
    let h = handle.trim_start_matches('@');
    let id: String = sqlx::query_scalar("SELECT id FROM users WHERE handle = $1 AND disabled = 0")
        .bind(h)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("user"))?;
    let mut p = profile(&state, &id).await?;
    if caller.user_id != id && !caller.is_admin() {
        p["email"] = json!(null);
        if let Some(skills) = p["skills"].as_array_mut() {
            skills.retain(|s| s["visibility"] == "internal");
        }
    }
    Ok(Json(p))
}

// ---------------------------------------------------------------------------
// Admin
// ---------------------------------------------------------------------------

async fn admin_overview(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    caller.require_admin()?;
    let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&state.db)
        .await?;
    let skills: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM skills")
        .fetch_one(&state.db)
        .await?;
    let today = db::today();
    let runs_today: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM runs WHERE created_at >= $1")
        .bind(&today)
        .fetch_one(&state.db)
        .await?;
    let queued: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM runs WHERE status IN ('queued', 'running')")
            .fetch_one(&state.db)
            .await?;
    let tokens: Option<i64> =
        sqlx::query_scalar("SELECT tokens FROM token_usage WHERE day = $1 AND user_id = '*'")
            .bind(&today)
            .fetch_optional(&state.db)
            .await?;
    let challenges = state.challenges();
    Ok(Json(json!({
        "users": users, "skills": skills, "runs_today": runs_today, "queued": queued,
        "tokens_today": tokens.unwrap_or(0), "budget_per_day": state.cfg.tokens_per_day, "budget_per_user_per_day": state.cfg.tokens_per_user_per_day,
        "challenges": challenges.by_id.len(),
        "challenge_problems": challenges.reports.values().filter(|r| !r.ok()).count() + challenges.load_errors.len(),
        "notes": *state.runner_notes,
        "auth_mode": state.cfg.auth_mode, "providers": state.cfg.providers,
    })))
}

async fn admin_users(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    caller.require_admin()?;
    let rows = sqlx::query(
        "SELECT u.id, u.handle, u.email, u.role, u.disabled, u.created_at, u.last_seen_at,
                (SELECT COUNT(*) FROM runs r WHERE r.user_id = u.id) AS runs,
                (SELECT COUNT(*) FROM skills s WHERE s.owner_id = u.id) AS skills
         FROM users u ORDER BY u.created_at",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({"users": rows.iter().map(|r| json!({
        "id": r.get::<String, _>("id"), "handle": r.get::<String, _>("handle"), "email": r.get::<Option<String>, _>("email"),
        "role": r.get::<String, _>("role"), "disabled": r.get::<i64, _>("disabled") != 0, "created_at": r.get::<String, _>("created_at"),
        "last_seen_at": r.get::<Option<String>, _>("last_seen_at"), "runs": r.get::<i64, _>("runs"), "skills": r.get::<i64, _>("skills"),
    })).collect::<Vec<_>>()})))
}

#[derive(Deserialize)]
struct UserUpdate {
    role: Option<String>,
    disabled: Option<bool>,
}

async fn admin_update_user(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<String>,
    Json(b): Json<UserUpdate>,
) -> ApiResult<Json<Value>> {
    caller.require_admin()?;
    if id == caller.user_id {
        return Err(ApiError::bad_request(
            "you can't change your own role or disable yourself",
        ));
    }
    if let Some(role) = &b.role {
        if !matches!(role.as_str(), "admin" | "member") {
            return Err(ApiError::bad_request("role is admin or member"));
        }
        sqlx::query("UPDATE users SET role = $1 WHERE id = $2")
            .bind(role)
            .bind(&id)
            .execute(&state.db)
            .await?;
    }
    if let Some(d) = b.disabled {
        sqlx::query("UPDATE users SET disabled = $1 WHERE id = $2")
            .bind(d as i64)
            .bind(&id)
            .execute(&state.db)
            .await?;
        if d {
            sqlx::query("DELETE FROM sessions WHERE user_id = $1")
                .bind(&id)
                .execute(&state.db)
                .await?;
            sqlx::query(
                "UPDATE api_keys SET revoked_at = $1 WHERE user_id = $2 AND revoked_at IS NULL",
            )
            .bind(db::now())
            .bind(&id)
            .execute(&state.db)
            .await?;
        }
    }
    db::audit(
        &state.db,
        Some(&caller.user_id),
        "admin.user_updated",
        Some(&id),
        Some(&format!("role={:?} disabled={:?}", b.role, b.disabled)),
    )
    .await;
    Ok(Json(json!({"status": "updated"})))
}

async fn admin_challenges(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    caller.require_admin()?;
    let c = state.challenges();
    Ok(Json(json!({
        "dirs": state.cfg.challenge_dirs, "builtin": !state.cfg.disable_builtin_challenges,
        "reports": c.reports.values().collect::<Vec<_>>(),
        "load_errors": c.load_errors,
    })))
}

async fn admin_reload(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    caller.require_admin()?;
    let c = state.reload_challenges().await?;
    crate::showdown::seed_suites(&state).await?;
    db::audit(
        &state.db,
        Some(&caller.user_id),
        "admin.challenges_reloaded",
        None,
        None,
    )
    .await;
    Ok(Json(
        json!({"loaded": c.by_id.len(), "problems": c.reports.values().filter(|r| !r.ok()).count() + c.load_errors.len()}),
    ))
}

#[derive(Deserialize)]
struct NewSuite {
    id: String,
    title: String,
    #[serde(default)]
    description: String,
    challenge_ids: Vec<String>,
}

async fn admin_create_suite(
    State(state): State<AppState>,
    caller: Caller,
    Json(b): Json<NewSuite>,
) -> ApiResult<Json<Value>> {
    caller.require_admin()?;
    if b.id.is_empty()
        || !b
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
    {
        return Err(ApiError::bad_request(
            "suite ids use lowercase letters, digits, - and .",
        ));
    }
    let challenges = state.challenges();
    for c in &b.challenge_ids {
        if challenges.get(c).is_none() {
            return Err(ApiError::bad_request(format!("no challenge {c}")));
        }
    }
    if b.challenge_ids.is_empty() {
        return Err(ApiError::bad_request("a suite needs challenges"));
    }
    sqlx::query("INSERT INTO showdown_suites (id, title, description, challenge_ids, enabled, created_at) VALUES ($1, $2, $3, $4, 1, $5)")
        .bind(&b.id)
        .bind(&b.title)
        .bind(&b.description)
        .bind(serde_json::to_string(&b.challenge_ids).unwrap_or_default())
        .bind(db::now())
        .execute(&state.db)
        .await
        .map_err(|_| ApiError::conflict(format!("a suite `{}` already exists", b.id)))?;
    Ok(Json(json!({"id": b.id})))
}

#[derive(Deserialize)]
struct SuiteUpdate {
    enabled: Option<bool>,
    title: Option<String>,
    description: Option<String>,
}

async fn admin_update_suite(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<String>,
    Json(b): Json<SuiteUpdate>,
) -> ApiResult<Json<Value>> {
    caller.require_admin()?;
    if let Some(e) = b.enabled {
        sqlx::query("UPDATE showdown_suites SET enabled = $1 WHERE id = $2")
            .bind(e as i64)
            .bind(&id)
            .execute(&state.db)
            .await?;
    }
    if let Some(t) = b.title {
        sqlx::query("UPDATE showdown_suites SET title = $1 WHERE id = $2")
            .bind(t)
            .bind(&id)
            .execute(&state.db)
            .await?;
    }
    if let Some(d) = b.description {
        sqlx::query("UPDATE showdown_suites SET description = $1 WHERE id = $2")
            .bind(d)
            .bind(&id)
            .execute(&state.db)
            .await?;
    }
    Ok(Json(json!({"status": "updated"})))
}
