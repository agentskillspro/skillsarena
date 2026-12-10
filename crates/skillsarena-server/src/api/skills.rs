//! Publishing skills under your account (`@handle/name`), the internal
//! catalogue, and Showdown views.

use crate::auth::{Caller, MaybeCaller};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};
use skillsarena_core::bundle;
use sqlx::Row;
use std::collections::BTreeMap;

#[derive(Deserialize, Default)]
pub struct PublishQuery {
    version: Option<String>,
    visibility: Option<String>,
    /// Comma-separated Showdown suites to enter.
    showdown: Option<String>,
    #[serde(default)]
    include_sensitive_files: bool,
}

#[derive(Deserialize)]
pub struct PublishJson {
    skill_md: String,
    /// Other files: relative path → base64.
    #[serde(default)]
    files: BTreeMap<String, String>,
    version: Option<String>,
    visibility: Option<String>,
    #[serde(default)]
    showdown: Vec<String>,
}

fn handle_param(h: &str) -> &str {
    h.strip_prefix('@').unwrap_or(h)
}

/// `POST /v1/skills` — publish. Body: a `tar.zst` bundle
/// (`Content-Type: application/zstd`, options in the query) or JSON.
pub async fn publish(
    State(state): State<AppState>,
    caller: Caller,
    Query(q): Query<PublishQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let (b, version, visibility, suites) = if ct.starts_with("application/json") {
        let j: PublishJson = serde_json::from_slice(&body)
            .map_err(|e| ApiError::bad_request(format!("bad JSON: {e}")))?;
        let mut files = BTreeMap::new();
        for (p, b64) in j.files {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64.as_bytes())
                .map_err(|_| ApiError::bad_request(format!("{p} isn't base64")))?;
            files.insert(p, bytes);
        }
        files.insert("SKILL.md".into(), j.skill_md.into_bytes());
        // Round-trip through the bundle format so every path gets the same checks.
        let packed =
            bundle::pack_files(&files, false).map_err(|e| ApiError::bad_request(e.to_string()))?;
        let b = bundle::unpack(&packed, false).map_err(|e| ApiError::bad_request(e.to_string()))?;
        (b, j.version, j.visibility, j.showdown)
    } else {
        let b = bundle::unpack(&body, q.include_sensitive_files)
            .map_err(|e| ApiError::bad_request(e.to_string()))?;
        let suites = q
            .showdown
            .map(|s| {
                s.split(',')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        (b, q.version, q.visibility, suites)
    };
    let visibility = visibility.unwrap_or_else(|| "internal".into());
    if !matches!(visibility.as_str(), "internal" | "private") {
        return Err(ApiError::bad_request("visibility is internal or private"));
    }

    let check = skillsarena_core::skill::check(&b.skill_md, &b.files);
    if !check.valid {
        let why = check
            .errors
            .iter()
            .map(|e| format!("{}: {}", e.code, e.message))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(ApiError::bad_request(format!(
            "the skill wouldn't load in Claude Code, so it can't be published ({why})"
        )));
    }
    skillsarena_core::name::validate_skill_name(&check.name)
        .map_err(|e| ApiError::bad_request(format!("skill name: {e}")))?;

    let existing =
        sqlx::query("SELECT id, latest_version FROM skills WHERE owner_id = $1 AND name = $2")
            .bind(&caller.user_id)
            .bind(&check.name)
            .fetch_optional(&state.db)
            .await?;
    let latest: Option<String> = existing.as_ref().and_then(|r| r.get("latest_version"));
    let version = skillsarena_core::name::next_version(
        version.as_deref(),
        check.version.as_deref(),
        latest.as_deref(),
    )
    .map_err(ApiError::conflict)?
    .to_string();

    let packed = bundle::pack_files(&b.all_files(), true)
        .map_err(|e| ApiError::bad_request(e.to_string()))?;
    let sha = skillsarena_core::sha256_hex(&packed);
    let key = format!("{}/{}/{}.tar.zst", caller.user_id, check.name, version);
    state.storage.put(&key, &packed).await?;

    let now = db::now();
    let skill_id = match &existing {
        Some(r) => r.get::<String, _>("id"),
        None => {
            let id = db::id("skl");
            sqlx::query("INSERT INTO skills (id, owner_id, name, description, visibility, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $6)")
                .bind(&id)
                .bind(&caller.user_id)
                .bind(&check.name)
                .bind(&check.description)
                .bind(&visibility)
                .bind(&now)
                .execute(&state.db)
                .await?;
            id
        }
    };
    let version_id = db::id("skv");
    let files: Vec<&String> = b.files.keys().collect();
    let r = sqlx::query(
        "INSERT INTO skill_versions (id, skill_id, version, sha256, size, storage_key, skill_md, file_list, skill_tokens, quality, lint_json, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(&version_id)
    .bind(&skill_id)
    .bind(&version)
    .bind(&sha)
    .bind(packed.len() as i64)
    .bind(&key)
    .bind(&b.skill_md)
    .bind(serde_json::to_string(&files).unwrap_or_default())
    .bind(check.skill_tokens as i64)
    .bind(check.quality as i64)
    .bind(serde_json::to_string(&check).unwrap_or_default())
    .bind(&now)
    .execute(&state.db)
    .await;
    if r.is_err() {
        return Err(ApiError::conflict(format!(
            "@{}/{} {version} already exists; versions can't be replaced",
            caller.handle, check.name
        )));
    }
    sqlx::query("UPDATE skills SET latest_version = $1, description = $2, visibility = $3, updated_at = $4 WHERE id = $5")
        .bind(&version)
        .bind(&check.description)
        .bind(&visibility)
        .bind(&now)
        .bind(&skill_id)
        .execute(&state.db)
        .await?;
    // Handles are part of skill names: they can't change after the first publish.
    sqlx::query("UPDATE users SET handle_locked = 1 WHERE id = $1")
        .bind(&caller.user_id)
        .execute(&state.db)
        .await?;
    let reference = format!("@{}/{}", caller.handle, check.name);
    db::audit(
        &state.db,
        Some(&caller.user_id),
        "skill.published",
        Some(&format!("{reference}@{version}")),
        None,
    )
    .await;

    // Showdown: suites asked for, plus the suite named after the skill if any.
    let mut wanted = suites;
    let auto: Vec<String> = sqlx::query_scalar("SELECT id FROM showdown_suites WHERE enabled = 1")
        .fetch_all(&state.db)
        .await?;
    for s in auto {
        if s.rsplit('.').next() == Some(check.name.as_str()) && !wanted.contains(&s) {
            wanted.push(s);
        }
    }
    // Entries already held by earlier versions move to the new one.
    let held: Vec<String> =
        sqlx::query_scalar("SELECT suite_id FROM showdown_entries WHERE skill_id = $1")
            .bind(&skill_id)
            .fetch_all(&state.db)
            .await?;
    for s in held {
        if !wanted.contains(&s) {
            wanted.push(s);
        }
    }
    let mut showdown = Vec::new();
    if visibility == "internal" {
        for s in wanted {
            match crate::showdown::enter(&state, &s, &skill_id, &version_id, &caller.user_id).await
            {
                Ok(n) => showdown.push(json!({"suite": s, "challenges": n})),
                Err(e) => showdown.push(json!({"suite": s, "error": e})),
            }
        }
    }
    Ok(Json(json!({
        "ref": reference,
        "version": version,
        "sha256": sha,
        "quality": check.quality,
        "skill_tokens": check.skill_tokens,
        "warnings": check.warnings,
        "url": format!("{}/skills/{}/{}", state.cfg.origin(), caller.handle, check.name),
        "showdown": showdown,
    })))
}

/// Can `caller` see a skill with this owner and visibility?
fn visible(caller: Option<&Caller>, owner_id: &str, visibility: &str) -> bool {
    match visibility {
        "internal" => caller.is_some(),
        _ => caller.is_some_and(|c| c.user_id == owner_id || c.is_admin()),
    }
}

#[derive(Deserialize)]
pub struct ListQuery {
    q: Option<String>,
    owner: Option<String>,
}

/// `GET /v1/skills` — the catalogue (signed-in people only: it's internal).
pub async fn list(
    State(state): State<AppState>,
    caller: Caller,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let rows = sqlx::query(
        "SELECT s.id, s.owner_id, s.name, s.description, s.visibility, s.latest_version, s.updated_at, u.handle,
                v.quality, v.skill_tokens,
                (SELECT MAX(r.rating) FROM ratings r WHERE r.subject_type = 'skill' AND r.subject_id = s.id) AS best_rating,
                (SELECT COUNT(*) FROM showdown_entries e WHERE e.skill_id = s.id) AS suites
         FROM skills s JOIN users u ON u.id = s.owner_id
         LEFT JOIN skill_versions v ON v.skill_id = s.id AND v.version = s.latest_version
         ORDER BY s.updated_at DESC LIMIT 500",
    )
    .fetch_all(&state.db)
    .await?;
    let needle = q.q.map(|s| s.to_lowercase());
    let owner = q.owner.map(|o| handle_param(&o).to_string());
    let skills: Vec<Value> = rows
        .iter()
        .filter(|r| {
            visible(
                Some(&caller),
                &r.get::<String, _>("owner_id"),
                &r.get::<String, _>("visibility"),
            )
        })
        .filter(|r| {
            owner
                .as_ref()
                .is_none_or(|o| &r.get::<String, _>("handle") == o)
        })
        .filter(|r| {
            needle.as_ref().is_none_or(|n| {
                r.get::<String, _>("name").to_lowercase().contains(n)
                    || r.get::<String, _>("description").to_lowercase().contains(n)
                    || r.get::<String, _>("handle").contains(n)
            })
        })
        .map(|r| {
            json!({
                "ref": format!("@{}/{}", r.get::<String, _>("handle"), r.get::<String, _>("name")),
                "handle": r.get::<String, _>("handle"),
                "name": r.get::<String, _>("name"),
                "description": r.get::<String, _>("description"),
                "visibility": r.get::<String, _>("visibility"),
                "version": r.get::<Option<String>, _>("latest_version"),
                "quality": r.get::<Option<i64>, _>("quality"),
                "skill_tokens": r.get::<Option<i64>, _>("skill_tokens"),
                "best_rating": r.get::<Option<i64>, _>("best_rating"),
                "suites": r.get::<i64, _>("suites"),
                "updated_at": r.get::<String, _>("updated_at"),
            })
        })
        .collect();
    Ok(Json(json!({"skills": skills})))
}

async fn find(state: &AppState, handle: &str, name: &str) -> ApiResult<sqlx::any::AnyRow> {
    sqlx::query("SELECT s.*, u.handle FROM skills s JOIN users u ON u.id = s.owner_id WHERE u.handle = $1 AND s.name = $2")
        .bind(handle_param(handle))
        .bind(name)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("skill"))
}

/// `GET /v1/skills/:handle/:name`
pub async fn get(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    Path((handle, name)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let s = find(&state, &handle, &name).await?;
    let owner_id: String = s.get("owner_id");
    if !visible(
        caller.as_ref(),
        &owner_id,
        &s.get::<String, _>("visibility"),
    ) {
        return Err(ApiError::not_found("skill"));
    }
    let sid: String = s.get("id");
    let versions = sqlx::query("SELECT id, version, sha256, size, skill_md, file_list, skill_tokens, quality, lint_json, created_at, yanked_at FROM skill_versions WHERE skill_id = $1 ORDER BY created_at DESC")
        .bind(&sid)
        .fetch_all(&state.db)
        .await?;
    let latest = versions
        .iter()
        .find(|v| v.get::<Option<String>, _>("yanked_at").is_none())
        .or(versions.first());
    let entries = sqlx::query(
        "SELECT e.suite_id, e.status, e.score, e.skill_version_id, t.title, r.rating, r.games, r.wins, r.losses, r.draws FROM showdown_entries e
         JOIN showdown_suites t ON t.id = e.suite_id
         LEFT JOIN ratings r ON r.subject_type = 'skill' AND r.subject_id = e.skill_id AND r.arena = 'showdown:' || e.suite_id
         WHERE e.skill_id = $1",
    )
    .bind(&sid)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({
        "ref": format!("@{}/{}", s.get::<String, _>("handle"), name),
        "handle": s.get::<String, _>("handle"),
        "name": name,
        "description": s.get::<String, _>("description"),
        "visibility": s.get::<String, _>("visibility"),
        "owned": caller.as_ref().is_some_and(|c| c.user_id == owner_id),
        "latest": latest.map(|v| json!({
            "version": v.get::<String, _>("version"),
            "skill_md": v.get::<String, _>("skill_md"),
            "files": serde_json::from_str::<Value>(&v.get::<String, _>("file_list")).unwrap_or(json!([])),
            "lint": serde_json::from_str::<Value>(&v.get::<String, _>("lint_json")).unwrap_or(json!(null)),
        })),
        "versions": versions.iter().map(|v| json!({
            "version": v.get::<String, _>("version"), "sha256": v.get::<String, _>("sha256"), "size": v.get::<i64, _>("size"),
            "skill_tokens": v.get::<i64, _>("skill_tokens"), "quality": v.get::<i64, _>("quality"),
            "created_at": v.get::<String, _>("created_at"), "yanked": v.get::<Option<String>, _>("yanked_at").is_some(),
        })).collect::<Vec<_>>(),
        "showdown": entries.iter().map(|e| json!({
            "suite": e.get::<String, _>("suite_id"), "title": e.get::<String, _>("title"), "status": e.get::<String, _>("status"),
            "score": e.get::<Option<f64>, _>("score"), "rating": e.get::<Option<i64>, _>("rating"), "games": e.get::<Option<i64>, _>("games"),
            "wins": e.get::<Option<i64>, _>("wins"), "losses": e.get::<Option<i64>, _>("losses"), "draws": e.get::<Option<i64>, _>("draws"),
        })).collect::<Vec<_>>(),
        "install": format!("skillsarena install @{}/{}", s.get::<String, _>("handle"), name),
    })))
}

/// `GET /v1/skills/:handle/:name/versions/:version/bundle` — `latest` works too.
pub async fn bundle_download(
    State(state): State<AppState>,
    caller: Caller,
    Path((handle, name, version)): Path<(String, String, String)>,
) -> ApiResult<Response> {
    let s = find(&state, &handle, &name).await?;
    if !visible(
        Some(&caller),
        &s.get::<String, _>("owner_id"),
        &s.get::<String, _>("visibility"),
    ) {
        return Err(ApiError::not_found("skill"));
    }
    let version = if version == "latest" {
        s.get::<Option<String>, _>("latest_version")
            .ok_or_else(|| ApiError::not_found("version"))?
    } else {
        version
    };
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT storage_key, sha256 FROM skill_versions WHERE skill_id = $1 AND version = $2",
    )
    .bind(s.get::<String, _>("id"))
    .bind(&version)
    .fetch_optional(&state.db)
    .await?;
    let (key, sha) = row.ok_or_else(|| ApiError::not_found("version"))?;
    let bytes = state
        .storage
        .get(&key)
        .await?
        .ok_or_else(|| ApiError::internal("bundle missing from storage"))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zstd".to_string()),
            ("x-skillsarena-sha256".parse().unwrap(), sha),
            ("x-skillsarena-version".parse().unwrap(), version),
        ],
        bytes,
    )
        .into_response())
}

async fn owned(
    state: &AppState,
    caller: &Caller,
    handle: &str,
    name: &str,
) -> ApiResult<sqlx::any::AnyRow> {
    let s = find(state, handle, name).await?;
    if s.get::<String, _>("owner_id") != caller.user_id && !caller.is_admin() {
        return Err(ApiError::forbidden(
            "only the owner (or an admin) can do that",
        ));
    }
    Ok(s)
}

/// `POST /v1/skills/:handle/:name/versions/:version/yank`
pub async fn yank(
    State(state): State<AppState>,
    caller: Caller,
    Path((handle, name, version)): Path<(String, String, String)>,
) -> ApiResult<Json<Value>> {
    let s = owned(&state, &caller, &handle, &name).await?;
    let n = sqlx::query("UPDATE skill_versions SET yanked_at = $1 WHERE skill_id = $2 AND version = $3 AND yanked_at IS NULL")
        .bind(db::now())
        .bind(s.get::<String, _>("id"))
        .bind(&version)
        .execute(&state.db)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found("version"));
    }
    db::audit(
        &state.db,
        Some(&caller.user_id),
        "skill.yanked",
        Some(&format!("@{handle}/{name}@{version}")),
        None,
    )
    .await;
    Ok(Json(json!({"status": "yanked"})))
}

#[derive(Deserialize)]
pub struct EnterBody {
    suite: String,
}

/// `POST /v1/skills/:handle/:name/showdown` — enter the latest version in a suite.
pub async fn enter_showdown(
    State(state): State<AppState>,
    caller: Caller,
    Path((handle, name)): Path<(String, String)>,
    Json(b): Json<EnterBody>,
) -> ApiResult<Json<Value>> {
    let s = owned(&state, &caller, &handle, &name).await?;
    if s.get::<String, _>("visibility") != "internal" {
        return Err(ApiError::bad_request(
            "private skills can't enter Showdown; make it internal first",
        ));
    }
    let vid: Option<String> = sqlx::query_scalar("SELECT id FROM skill_versions WHERE skill_id = $1 AND yanked_at IS NULL ORDER BY created_at DESC LIMIT 1")
        .bind(s.get::<String, _>("id"))
        .fetch_optional(&state.db)
        .await?;
    let vid = vid.ok_or_else(|| ApiError::bad_request("publish a version first"))?;
    crate::budget::check(&state, &caller.user_id).await?;
    let n = crate::showdown::enter(
        &state,
        &b.suite,
        &s.get::<String, _>("id"),
        &vid,
        &s.get::<String, _>("owner_id"),
    )
    .await
    .map_err(ApiError::bad_request)?;
    Ok(Json(json!({"suite": b.suite, "challenges": n})))
}

/// `GET /v1/showdown` — suites.
pub async fn suites(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let rows = sqlx::query(
        "SELECT t.id, t.title, t.description, t.challenge_ids, t.enabled,
                (SELECT COUNT(*) FROM showdown_entries e WHERE e.suite_id = t.id) AS entries,
                (SELECT COUNT(*) FROM showdown_matches m WHERE m.suite_id = t.id) AS matches
         FROM showdown_suites t ORDER BY entries DESC, t.title",
    )
    .fetch_all(&state.db)
    .await?;
    let suites: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"id": r.get::<String, _>("id"), "title": r.get::<String, _>("title"), "description": r.get::<String, _>("description"),
                   "challenges": serde_json::from_str::<Value>(&r.get::<String, _>("challenge_ids")).unwrap_or(json!([])),
                   "enabled": r.get::<i64, _>("enabled") != 0, "entries": r.get::<i64, _>("entries"), "matches": r.get::<i64, _>("matches")})
        })
        .collect();
    Ok(Json(
        json!({"enabled": state.cfg.showdown_enabled, "samples": state.cfg.showdown_samples, "suites": suites}),
    ))
}

/// `GET /v1/showdown/:suite` — the leaderboard and recent games.
pub async fn suite(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let t = sqlx::query("SELECT * FROM showdown_suites WHERE id = $1")
        .bind(&id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("suite"))?;
    let arena = crate::showdown::arena(&id);
    let rows = sqlx::query(
        "SELECT s.id, s.name, s.owner_id, s.visibility, u.handle, e.status, e.score, v.version, v.quality, v.skill_tokens,
                COALESCE(r.rating, $1) AS rating, COALESCE(r.games, 0) AS games, COALESCE(r.wins, 0) AS wins, COALESCE(r.losses, 0) AS losses, COALESCE(r.draws, 0) AS draws
         FROM showdown_entries e JOIN skills s ON s.id = e.skill_id JOIN users u ON u.id = s.owner_id
         JOIN skill_versions v ON v.id = e.skill_version_id
         LEFT JOIN ratings r ON r.subject_type = 'skill' AND r.subject_id = s.id AND r.arena = $2
         WHERE e.suite_id = $3 ORDER BY rating DESC, e.score DESC",
    )
    .bind(skillsarena_core::elo::INITIAL_RATING as i64)
    .bind(&arena)
    .bind(&id)
    .fetch_all(&state.db)
    .await?;
    let mut rank = 0;
    let board: Vec<Value> = rows
        .iter()
        .filter(|r| visible(Some(&caller), &r.get::<String, _>("owner_id"), &r.get::<String, _>("visibility")))
        .map(|r| {
            let rating: i64 = r.get("rating");
            let status: String = r.get("status");
            if status == "scored" {
                rank += 1;
            }
            json!({
                "rank": if status == "scored" { json!(rank) } else { json!(null) },
                "ref": format!("@{}/{}", r.get::<String, _>("handle"), r.get::<String, _>("name")),
                "version": r.get::<String, _>("version"), "status": status, "score": r.get::<Option<f64>, _>("score"),
                "rating": rating, "tier": skillsarena_core::elo::tier(rating as i32).name,
                "games": r.get::<i64, _>("games"), "wins": r.get::<i64, _>("wins"), "losses": r.get::<i64, _>("losses"), "draws": r.get::<i64, _>("draws"),
                "quality": r.get::<i64, _>("quality"), "skill_tokens": r.get::<i64, _>("skill_tokens"),
            })
        })
        .collect();
    let matches = sqlx::query(
        "SELECT m.outcome, m.a_score, m.b_score, m.a_delta, m.b_delta, m.at, ua.handle AS ah, sa.name AS an, ub.handle AS bh, sb.name AS bn
         FROM showdown_matches m JOIN skills sa ON sa.id = m.a_skill JOIN users ua ON ua.id = sa.owner_id
         JOIN skills sb ON sb.id = m.b_skill JOIN users ub ON ub.id = sb.owner_id
         WHERE m.suite_id = $1 ORDER BY m.at DESC LIMIT 25",
    )
    .bind(&id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(json!({
        "id": id,
        "title": t.get::<String, _>("title"),
        "description": t.get::<String, _>("description"),
        "challenges": serde_json::from_str::<Value>(&t.get::<String, _>("challenge_ids")).unwrap_or(json!([])),
        "enabled": t.get::<i64, _>("enabled") != 0,
        "leaderboard": board,
        "matches": matches.iter().map(|m| json!({
            "a": format!("@{}/{}", m.get::<String, _>("ah"), m.get::<String, _>("an")), "b": format!("@{}/{}", m.get::<String, _>("bh"), m.get::<String, _>("bn")),
            "outcome": m.get::<String, _>("outcome"), "a_score": m.get::<f64, _>("a_score"), "b_score": m.get::<f64, _>("b_score"),
            "a_delta": m.get::<i64, _>("a_delta"), "b_delta": m.get::<i64, _>("b_delta"), "at": m.get::<String, _>("at"),
        })).collect::<Vec<_>>(),
    })))
}
