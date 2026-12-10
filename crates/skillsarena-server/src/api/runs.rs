//! Playing: challenges, runs, and the Daily, Ladder and Coach modes.

use crate::auth::{Caller, MaybeCaller};
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::live::challenge_view;
use crate::state::AppState;
use axum::Json;
use axum::extract::{Path, Query, State};
use rand::seq::IndexedRandom;
use serde::Deserialize;
use serde_json::{Value, json};
use skillsarena_core::challenge::{Challenge, Mode};
use sqlx::Row;

/// Largest SKILL.md accepted from the editor.
const MAX_SKILL_MD: usize = 64 * 1024;
/// Runs one person may have waiting at once.
const MAX_PENDING_PER_USER: i64 = 4;

fn mode_for(kind: &str) -> Option<Mode> {
    match kind {
        "daily" => Some(Mode::Daily),
        "ladder" => Some(Mode::Ladder),
        "coach" => Some(Mode::Coach),
        "live" => Some(Mode::Live),
        _ => None,
    }
}

/// Queue a run of `skill_md` on a challenge. Shared by every mode.
pub async fn submit(
    state: &AppState,
    caller: &Caller,
    challenge_id: &str,
    skill_md: &str,
    kind: &str,
    context: Option<String>,
) -> ApiResult<String> {
    let challenges = state.challenges();
    let c = challenges
        .get(challenge_id)
        .ok_or_else(|| ApiError::not_found("challenge"))?;
    if let Some(mode) = mode_for(kind)
        && !c.spec.modes.contains(&mode)
    {
        return Err(ApiError::bad_request(format!(
            "{challenge_id} isn't part of {kind}"
        )));
    }
    state.runners.pick(c, None).map_err(ApiError::unavailable)?;
    if skill_md.trim().is_empty() {
        return Err(ApiError::bad_request("the skill is empty"));
    }
    if skill_md.len() > MAX_SKILL_MD {
        return Err(ApiError::bad_request(format!(
            "SKILL.md is limited to {} KB here; publish larger skills as a bundle",
            MAX_SKILL_MD / 1024
        )));
    }
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM runs WHERE user_id = $1 AND status IN ('queued', 'running')",
    )
    .bind(&caller.user_id)
    .fetch_one(&state.db)
    .await?;
    if pending >= MAX_PENDING_PER_USER {
        return Err(ApiError::too_many(
            "you have several runs in progress; wait for one to finish",
        ));
    }
    crate::budget::check(state, &caller.user_id).await?;
    let id = db::id("run");
    sqlx::query(
        "INSERT INTO runs (id, kind, user_id, challenge_id, challenge_hash, skill_sha256, skill_md, context, samples, status, created_at)
         VALUES ($1, $2, $3, $4, $5, '', $6, $7, $8, 'queued', $9)",
    )
    .bind(&id)
    .bind(kind)
    .bind(&caller.user_id)
    .bind(challenge_id)
    .bind(&c.content_hash)
    .bind(skill_md)
    .bind(context)
    .bind(state.cfg.play_samples as i64)
    .bind(db::now())
    .execute(&state.db)
    .await?;
    state.jobs.enqueue(&id);
    Ok(id)
}

fn summary(state: &AppState, c: &Challenge) -> Value {
    json!({
        "id": c.global_id(),
        "pack": c.pack,
        "title": c.spec.title,
        "difficulty": c.spec.difficulty,
        "competencies": c.spec.competencies,
        "modes": c.spec.modes,
        "tasks": c.spec.tasks.len(),
        "needs_agent": c.needs_agent(),
        "playable": state.runners.can_play(c),
        "routing": c.spec.routing.is_some(),
    })
}

#[derive(Deserialize)]
pub struct ListQuery {
    mode: Option<Mode>,
}

/// `GET /v1/challenges`
pub async fn list_challenges(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let challenges = state.challenges();
    let mut best = std::collections::HashMap::new();
    if let Some(c) = &caller {
        let rows = sqlx::query("SELECT challenge_id, MAX(points) AS best FROM runs WHERE user_id = $1 AND outcome = 'scored' GROUP BY challenge_id")
            .bind(&c.user_id)
            .fetch_all(&state.db)
            .await?;
        for r in rows {
            best.insert(
                r.get::<String, _>("challenge_id"),
                r.get::<Option<i64>, _>("best"),
            );
        }
    }
    let list: Vec<Value> = challenges
        .by_id
        .values()
        .filter(|c| q.mode.is_none_or(|m| c.spec.modes.contains(&m)))
        .map(|c| {
            let mut v = summary(&state, c);
            v["my_best"] = json!(best.get(&c.global_id()).cloned().flatten());
            v
        })
        .collect();
    Ok(Json(json!({"challenges": list})))
}

async fn challenge_leaderboard(state: &AppState, id: &str, limit: i64) -> ApiResult<Vec<Value>> {
    let rows = sqlx::query(
        "SELECT u.handle, MAX(r.points) AS best, COUNT(*) AS runs FROM runs r JOIN users u ON u.id = r.user_id
         WHERE r.challenge_id = $1 AND r.outcome = 'scored' AND r.kind <> 'showdown' GROUP BY u.handle ORDER BY best DESC LIMIT $2",
    )
    .bind(id)
    .bind(limit)
    .fetch_all(&state.db)
    .await?;
    Ok(rows.iter().map(|r| json!({"handle": r.get::<String, _>("handle"), "best": r.get::<Option<i64>, _>("best"), "runs": r.get::<i64, _>("runs")})).collect())
}

/// `GET /v1/challenges/:pack/:id`
pub async fn get_challenge(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
    Path((pack, id)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let gid = format!("{pack}/{id}");
    let challenges = state.challenges();
    let c = challenges
        .get(&gid)
        .ok_or_else(|| ApiError::not_found("challenge"))?;
    let mut v = challenge_view(c);
    v["summary"] = summary(&state, c);
    v["scoring"] = json!(c.spec.scoring);
    v["runner"] = json!(c.spec.runner);
    v["routing"] = json!(c.spec.routing.as_ref().map(|r| json!({"should_trigger": r.should_trigger.len() , "should_not_trigger": r.should_not_trigger.len(), "distractors": r.distractors.len()})));
    v["unavailable_reason"] = json!(state.runners.pick(c, None).err());
    v["leaderboard"] = json!(challenge_leaderboard(&state, &gid, 10).await?);
    if let Some(caller) = caller {
        let rows = sqlx::query("SELECT id, kind, status, outcome, points, created_at FROM runs WHERE user_id = $1 AND challenge_id = $2 ORDER BY created_at DESC LIMIT 20")
            .bind(&caller.user_id)
            .bind(&gid)
            .fetch_all(&state.db)
            .await?;
        v["my_runs"] = json!(rows.iter().map(run_row_summary).collect::<Vec<_>>());
    }
    Ok(Json(v))
}

fn run_row_summary(r: &sqlx::any::AnyRow) -> Value {
    json!({
        "id": r.get::<String, _>("id"),
        "kind": r.get::<String, _>("kind"),
        "status": r.get::<String, _>("status"),
        "outcome": r.get::<Option<String>, _>("outcome"),
        "points": r.get::<Option<i64>, _>("points"),
        "created_at": r.get::<String, _>("created_at"),
    })
}

#[derive(Deserialize)]
pub struct LintBody {
    skill_md: String,
    #[serde(default)]
    challenge_id: Option<String>,
}

/// `POST /v1/lint` — pruf's checks plus the challenge's gate, for the editor.
pub async fn lint(
    State(state): State<AppState>,
    Json(b): Json<LintBody>,
) -> ApiResult<Json<Value>> {
    if b.skill_md.len() > MAX_SKILL_MD {
        return Err(ApiError::bad_request("too large"));
    }
    let check = skillsarena_core::skill::check(&b.skill_md, &Default::default());
    let mut v = json!(check);
    if let Some(cid) = b.challenge_id {
        let challenges = state.challenges();
        if let Some(c) = challenges.get(&cid) {
            v["budget"] = json!(c.spec.budget.skill_tokens);
            v["gate"] = json!(skillsarena_core::scoring::gate(&c.spec, &check).err());
        }
    }
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct PracticeBody {
    challenge_id: String,
    skill_md: String,
}

/// `POST /v1/runs` — practice on any challenge.
pub async fn practice(
    State(state): State<AppState>,
    caller: Caller,
    Json(b): Json<PracticeBody>,
) -> ApiResult<Json<Value>> {
    let id = submit(
        &state,
        &caller,
        &b.challenge_id,
        &b.skill_md,
        "practice",
        None,
    )
    .await?;
    Ok(Json(json!({"run_id": id})))
}

/// Strip what players mustn't see: hidden tasks' details.
fn redact_report(mut report: Value, challenge: Option<&Challenge>) -> Value {
    let hidden: Vec<String> = challenge
        .map(|c| {
            c.spec
                .tasks
                .iter()
                .filter(|t| t.hidden)
                .map(|t| t.id.clone())
                .collect()
        })
        .unwrap_or_default();
    if let Some(tasks) = report.get_mut("tasks").and_then(|t| t.as_array_mut()) {
        for t in tasks {
            let id = t["task_id"].as_str().unwrap_or("").to_string();
            if hidden.contains(&id) {
                t["hidden"] = json!(true);
                t["graders"] = json!([]);
                t["excerpt"] = json!("");
                if t["error"].is_string() {
                    t["error"] = json!("this hidden task couldn't be graded");
                }
            }
        }
    }
    report
}

/// `GET /v1/runs/:id`
pub async fn get_run(
    State(state): State<AppState>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let r = sqlx::query("SELECT * FROM runs WHERE id = $1")
        .bind(&id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(|| ApiError::not_found("run"))?;
    let owner: Option<String> = r.get("user_id");
    if owner.as_deref() != Some(caller.user_id.as_str()) && !caller.is_admin() {
        return Err(ApiError::not_found("run"));
    }
    let cid: String = r.get("challenge_id");
    let challenges = state.challenges();
    let c = challenges.get(&cid);
    let status: String = r.get("status");
    let report = r
        .get::<Option<String>, _>("report_json")
        .and_then(|j| serde_json::from_str::<Value>(&j).ok());
    let report = report.map(|rep| {
        if caller.is_admin() && owner.as_deref() != Some(caller.user_id.as_str()) {
            rep
        } else {
            redact_report(rep, c)
        }
    });
    let position = if status == "queued" {
        let created: String = r.get("created_at");
        Some(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM runs WHERE status = 'queued' AND created_at < $1",
            )
            .bind(created)
            .fetch_one(&state.db)
            .await?
                + 1,
        )
    } else {
        None
    };
    Ok(Json(json!({
        "id": id,
        "kind": r.get::<String, _>("kind"),
        "challenge_id": cid,
        "challenge_title": c.map(|c| c.spec.title.clone()),
        "status": status,
        "queue_position": position,
        "outcome": r.get::<Option<String>, _>("outcome"),
        "points": r.get::<Option<i64>, _>("points"),
        "runner_profile": r.get::<Option<String>, _>("runner_profile"),
        "skill_md": r.get::<String, _>("skill_md"),
        "context": r.get::<Option<String>, _>("context"),
        "error": r.get::<Option<String>, _>("error"),
        "created_at": r.get::<String, _>("created_at"),
        "finished_at": r.get::<Option<String>, _>("finished_at"),
        "report": report,
    })))
}

/// `GET /v1/runs` — my recent runs.
pub async fn my_runs(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    let rows = sqlx::query("SELECT id, kind, challenge_id, status, outcome, points, created_at FROM runs WHERE user_id = $1 ORDER BY created_at DESC LIMIT 50")
        .bind(&caller.user_id)
        .fetch_all(&state.db)
        .await?;
    let runs: Vec<Value> = rows
        .iter()
        .map(|r| {
            let mut v = run_row_summary(r);
            v["challenge_id"] = json!(r.get::<String, _>("challenge_id"));
            v
        })
        .collect();
    Ok(Json(json!({"runs": runs})))
}

// ---------------------------------------------------------------------------
// Daily
// ---------------------------------------------------------------------------

/// Today's challenge: picked once per day per instance, deterministically
/// from the Daily pool, and remembered.
pub async fn today_challenge(state: &AppState, day: &str) -> ApiResult<Option<String>> {
    if let Some(c) =
        sqlx::query_scalar::<_, String>("SELECT challenge_id FROM daily_challenges WHERE day = $1")
            .bind(day)
            .fetch_optional(&state.db)
            .await?
    {
        return Ok(Some(c));
    }
    let challenges = state.challenges();
    let pool: Vec<String> = challenges
        .in_mode(Mode::Daily)
        .filter(|c| !c.needs_agent() && state.runners.can_play(c))
        .map(|c| c.global_id())
        .collect();
    if pool.is_empty() {
        return Ok(None);
    }
    let salt = db::instance_id(&state.db).await?;
    let h = db::hash_secret(&format!("{salt}:{day}"));
    let idx = u64::from_str_radix(&h[..12], 16).unwrap_or(0) as usize % pool.len();
    sqlx::query("INSERT INTO daily_challenges (day, challenge_id) VALUES ($1, $2) ON CONFLICT (day) DO NOTHING").bind(day).bind(&pool[idx]).execute(&state.db).await?;
    Ok(
        sqlx::query_scalar("SELECT challenge_id FROM daily_challenges WHERE day = $1")
            .bind(day)
            .fetch_optional(&state.db)
            .await?,
    )
}

async fn daily_board(state: &AppState, day: &str, limit: i64) -> ApiResult<Vec<Value>> {
    let rows = sqlx::query(
        "SELECT u.handle, MAX(r.points) AS best, COUNT(*) AS attempts, MIN(r.finished_at) AS first_at FROM runs r JOIN users u ON u.id = r.user_id
         WHERE r.kind = 'daily' AND r.context = $1 AND r.outcome = 'scored' GROUP BY u.handle ORDER BY best DESC, first_at ASC LIMIT $2",
    )
    .bind(day)
    .bind(limit)
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .iter()
        .enumerate()
        .map(|(i, r)| json!({"rank": i + 1, "handle": r.get::<String, _>("handle"), "best": r.get::<Option<i64>, _>("best"), "attempts": r.get::<i64, _>("attempts")}))
        .collect())
}

/// `GET /v1/daily`
pub async fn daily(
    State(state): State<AppState>,
    MaybeCaller(caller): MaybeCaller,
) -> ApiResult<Json<Value>> {
    let day = db::today();
    let Some(cid) = today_challenge(&state, &day).await? else {
        return Err(ApiError::unavailable(
            "no Daily challenge can run here yet (is a model configured?)",
        ));
    };
    let challenges = state.challenges();
    let c = challenges
        .get(&cid)
        .ok_or_else(|| ApiError::not_found("today's challenge"))?;
    let mut mine = json!(null);
    if let Some(caller) = caller {
        let r = sqlx::query("SELECT COUNT(*) AS n, MAX(points) AS best FROM runs WHERE user_id = $1 AND kind = 'daily' AND context = $2")
            .bind(&caller.user_id)
            .bind(&day)
            .fetch_one(&state.db)
            .await?;
        let last: Option<String> = sqlx::query_scalar("SELECT id FROM runs WHERE user_id = $1 AND kind = 'daily' AND context = $2 ORDER BY created_at DESC LIMIT 1")
            .bind(&caller.user_id)
            .bind(&day)
            .fetch_optional(&state.db)
            .await?;
        mine = json!({"attempts": r.get::<i64, _>("n"), "best": r.get::<Option<i64>, _>("best"), "last_run": last});
    }
    Ok(Json(json!({
        "day": day,
        "challenge": challenge_view(c),
        "attempts_allowed": state.cfg.daily_attempts,
        "me": mine,
        "leaderboard": daily_board(&state, &day, 10).await?,
    })))
}

#[derive(Deserialize)]
pub struct SkillBody {
    skill_md: String,
}

/// `POST /v1/daily/submit`
pub async fn daily_submit(
    State(state): State<AppState>,
    caller: Caller,
    Json(b): Json<SkillBody>,
) -> ApiResult<Json<Value>> {
    let day = db::today();
    let cid = today_challenge(&state, &day)
        .await?
        .ok_or_else(|| ApiError::unavailable("no Daily challenge today"))?;
    let used: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM runs WHERE user_id = $1 AND kind = 'daily' AND context = $2",
    )
    .bind(&caller.user_id)
    .bind(&day)
    .fetch_one(&state.db)
    .await?;
    if used >= state.cfg.daily_attempts as i64 {
        return Err(ApiError::too_many(format!(
            "that's all {} attempts for today; a new Daily starts at midnight UTC",
            state.cfg.daily_attempts
        )));
    }
    let id = submit(&state, &caller, &cid, &b.skill_md, "daily", Some(day)).await?;
    Ok(Json(json!({"run_id": id})))
}

#[derive(Deserialize)]
pub struct DayQuery {
    day: Option<String>,
}

/// `GET /v1/daily/leaderboard?day=YYYY-MM-DD`
pub async fn daily_leaderboard(
    State(state): State<AppState>,
    Query(q): Query<DayQuery>,
) -> ApiResult<Json<Value>> {
    let day = q.day.unwrap_or_else(db::today);
    let cid: Option<String> =
        sqlx::query_scalar("SELECT challenge_id FROM daily_challenges WHERE day = $1")
            .bind(&day)
            .fetch_optional(&state.db)
            .await?;
    Ok(Json(
        json!({"day": day, "challenge_id": cid, "leaderboard": daily_board(&state, &day, 100).await?}),
    ))
}

// ---------------------------------------------------------------------------
// Ladder
// ---------------------------------------------------------------------------

/// `GET /v1/ladder` — my rating and a challenge at my level.
pub async fn ladder(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    let r = crate::ratings::get(&state.db, "user", &caller.user_id, "ladder").await?;
    let recent: Vec<String> = sqlx::query_scalar("SELECT challenge_id FROM runs WHERE user_id = $1 AND kind = 'ladder' ORDER BY created_at DESC LIMIT 3")
        .bind(&caller.user_id)
        .fetch_all(&state.db)
        .await?;
    let challenges = state.challenges();
    let pool: Vec<&Challenge> = challenges
        .in_mode(Mode::Ladder)
        .filter(|c| state.runners.can_play(c))
        .collect();
    let target = (((r.rating - 800) as f64 / 200.0).round() as i64 + 1).clamp(1, 5);
    let fresh: Vec<&&Challenge> = pool
        .iter()
        .filter(|c| !recent.contains(&c.global_id()))
        .collect();
    let candidates: Vec<&&Challenge> = if fresh.is_empty() {
        pool.iter().collect()
    } else {
        fresh
    };
    let closest = candidates
        .iter()
        .map(|c| (c.spec.difficulty as i64 - target).abs())
        .min();
    let next = closest.and_then(|d| {
        let best: Vec<&&&Challenge> = candidates
            .iter()
            .filter(|c| (c.spec.difficulty as i64 - target).abs() == d)
            .collect();
        best.choose(&mut rand::rng()).map(|c| challenge_view(c))
    });
    let history = sqlx::query("SELECT delta, rating_after, at FROM rating_events WHERE subject_type = 'user' AND subject_id = $1 AND arena = 'ladder' ORDER BY at DESC LIMIT 30")
        .bind(&caller.user_id)
        .fetch_all(&state.db)
        .await?;
    let tier = skillsarena_core::elo::tier(r.rating as i32);
    Ok(Json(json!({
        "rating": r.rating, "games": r.games, "peak": r.peak,
        "tier": {"name": tier.name, "color": tier.color},
        "next": next,
        "history": history.iter().rev().map(|h| json!({"delta": h.get::<i64, _>("delta"), "rating": h.get::<i64, _>("rating_after"), "at": h.get::<String, _>("at")})).collect::<Vec<_>>(),
    })))
}

/// `POST /v1/ladder/submit`
pub async fn ladder_submit(
    State(state): State<AppState>,
    caller: Caller,
    Json(b): Json<PracticeBody>,
) -> ApiResult<Json<Value>> {
    let id = submit(
        &state,
        &caller,
        &b.challenge_id,
        &b.skill_md,
        "ladder",
        None,
    )
    .await?;
    Ok(Json(json!({"run_id": id})))
}

/// `GET /v1/leaderboards/:arena` — `ladder` or `live`.
pub async fn rating_leaderboard(
    State(state): State<AppState>,
    Path(arena): Path<String>,
) -> ApiResult<Json<Value>> {
    if !matches!(arena.as_str(), "ladder" | "live") {
        return Err(ApiError::not_found("leaderboard"));
    }
    let rows = sqlx::query(
        "SELECT u.handle, u.display_name, r.rating, r.games, r.wins, r.peak FROM ratings r JOIN users u ON u.id = r.subject_id
         WHERE r.subject_type = 'user' AND r.arena = $1 AND u.disabled = 0 ORDER BY r.rating DESC LIMIT 100",
    )
    .bind(&arena)
    .fetch_all(&state.db)
    .await?;
    let list: Vec<Value> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let rating: i64 = r.get("rating");
            let tier = skillsarena_core::elo::tier(rating as i32);
            json!({"rank": i + 1, "handle": r.get::<String, _>("handle"), "display_name": r.get::<Option<String>, _>("display_name"), "rating": rating,
                   "tier": {"name": tier.name, "color": tier.color}, "games": r.get::<i64, _>("games"), "wins": r.get::<i64, _>("wins"), "peak": r.get::<i64, _>("peak")})
        })
        .collect();
    Ok(Json(json!({"arena": arena, "leaderboard": list})))
}

// ---------------------------------------------------------------------------
// Coach
// ---------------------------------------------------------------------------

async fn competencies(
    state: &AppState,
    user_id: &str,
) -> ApiResult<Vec<skillsarena_core::adaptive::CompetencyState>> {
    let rows = sqlx::query(
        "SELECT competency, alpha, beta, attempts FROM player_competencies WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await?;
    Ok(rows
        .iter()
        .map(|r| skillsarena_core::adaptive::CompetencyState {
            competency: r.get("competency"),
            alpha: r.get("alpha"),
            beta: r.get("beta"),
            attempts: r.get("attempts"),
        })
        .collect())
}

async fn open_session(state: &AppState, user_id: &str) -> ApiResult<Option<sqlx::any::AnyRow>> {
    Ok(sqlx::query("SELECT * FROM coach_sessions WHERE user_id = $1 AND ended_at IS NULL ORDER BY started_at DESC LIMIT 1").bind(user_id).fetch_optional(&state.db).await?)
}

/// `GET /v1/coach`
pub async fn coach(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    let comps = competencies(&state, &caller.user_id).await?;
    let session = open_session(&state, &caller.user_id).await?;
    let challenges = state.challenges();
    let session = match session {
        None => json!(null),
        Some(s) => {
            let current = s
                .get::<Option<String>, _>("current_challenge")
                .and_then(|cid| challenges.get(&cid).map(challenge_view));
            json!({"id": s.get::<String, _>("id"), "attempts": s.get::<i64, _>("attempts"), "xp": s.get::<i64, _>("xp"), "hints_used": s.get::<i64, _>("hints_used"), "challenge": current})
        }
    };
    let total_xp: Option<i64> =
        sqlx::query_scalar("SELECT CAST(SUM(xp) AS BIGINT) FROM coach_sessions WHERE user_id = $1")
            .bind(&caller.user_id)
            .fetch_one(&state.db)
            .await?;
    let mut comps_v: Vec<Value> = comps.iter().map(|c| json!({"competency": c.competency, "mastery": c.mastery(), "confidence": c.confidence(), "attempts": c.attempts})).collect();
    comps_v.sort_by(|a, b| {
        a["mastery"]
            .as_f64()
            .partial_cmp(&b["mastery"].as_f64())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(Json(
        json!({"competencies": comps_v, "session": session, "total_xp": total_xp.unwrap_or(0)}),
    ))
}

/// `POST /v1/coach/next` — pick the next challenge for me.
pub async fn coach_next(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    let comps = competencies(&state, &caller.user_id).await?;
    let challenges = state.challenges();
    let candidates: Vec<skillsarena_core::adaptive::Candidate> = challenges
        .in_mode(Mode::Coach)
        .filter(|c| state.runners.can_play(c))
        .map(|c| skillsarena_core::adaptive::Candidate {
            id: c.global_id(),
            competencies: c.spec.competencies.clone(),
            difficulty: c.spec.difficulty,
        })
        .collect();
    let recent: Vec<String> = sqlx::query_scalar("SELECT challenge_id FROM runs WHERE user_id = $1 AND kind = 'coach' ORDER BY created_at DESC LIMIT 5")
        .bind(&caller.user_id)
        .fetch_all(&state.db)
        .await?;
    let pick = {
        let mut rng = rand::rng();
        skillsarena_core::adaptive::next_challenge(&mut rng, &comps, &candidates, &recent)
            .map(|c| c.id.clone())
    };
    let pick = pick.ok_or_else(|| ApiError::unavailable("no Coach challenges can run here yet"))?;
    let sid = match open_session(&state, &caller.user_id).await? {
        Some(s) => s.get::<String, _>("id"),
        None => {
            let id = db::id("cch");
            sqlx::query("INSERT INTO coach_sessions (id, user_id, started_at) VALUES ($1, $2, $3)")
                .bind(&id)
                .bind(&caller.user_id)
                .bind(db::now())
                .execute(&state.db)
                .await?;
            id
        }
    };
    sqlx::query("UPDATE coach_sessions SET current_challenge = $1, hints_used = 0 WHERE id = $2")
        .bind(&pick)
        .bind(&sid)
        .execute(&state.db)
        .await?;
    let c = challenges
        .get(&pick)
        .ok_or_else(|| ApiError::not_found("challenge"))?;
    Ok(Json(
        json!({"session_id": sid, "challenge": challenge_view(c)}),
    ))
}

/// `POST /v1/coach/submit`
pub async fn coach_submit(
    State(state): State<AppState>,
    caller: Caller,
    Json(b): Json<SkillBody>,
) -> ApiResult<Json<Value>> {
    let s = open_session(&state, &caller.user_id)
        .await?
        .ok_or_else(|| ApiError::bad_request("start a coach session first"))?;
    let cid: String = s
        .get::<Option<String>, _>("current_challenge")
        .ok_or_else(|| ApiError::bad_request("pick a challenge first"))?;
    let id = submit(
        &state,
        &caller,
        &cid,
        &b.skill_md,
        "coach",
        Some(s.get("id")),
    )
    .await?;
    Ok(Json(json!({"run_id": id})))
}

/// `POST /v1/coach/hint` — a nudge from your last attempt's failed checks
/// (visible tasks only) and pruf's lint, never the answer.
pub async fn coach_hint(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    let s = open_session(&state, &caller.user_id)
        .await?
        .ok_or_else(|| ApiError::bad_request("start a coach session first"))?;
    let sid: String = s.get("id");
    let cid: Option<String> = s.get("current_challenge");
    let cid = cid.ok_or_else(|| ApiError::bad_request("pick a challenge first"))?;
    sqlx::query("UPDATE coach_sessions SET hints_used = hints_used + 1 WHERE id = $1")
        .bind(&sid)
        .execute(&state.db)
        .await?;
    let challenges = state.challenges();
    let c = challenges
        .get(&cid)
        .ok_or_else(|| ApiError::not_found("challenge"))?;
    let last: Option<(String, Option<String>)> = sqlx::query_as("SELECT skill_md, report_json FROM runs WHERE user_id = $1 AND context = $2 AND challenge_id = $3 AND status = 'done' ORDER BY created_at DESC LIMIT 1")
        .bind(&caller.user_id)
        .bind(&sid)
        .bind(&cid)
        .fetch_optional(&state.db)
        .await?;
    let mut hints = Vec::new();
    if let Some((skill_md, report)) = last {
        let check = skillsarena_core::skill::check(&skill_md, &Default::default());
        for e in check.errors.iter().chain(check.warnings.iter()).take(2) {
            hints.push(format!("pruf {}: {}", e.code, e.message));
        }
        if let Some(rep) = report.and_then(|r| serde_json::from_str::<Value>(&r).ok()) {
            let hidden: Vec<&str> = c
                .spec
                .tasks
                .iter()
                .filter(|t| t.hidden)
                .map(|t| t.id.as_str())
                .collect();
            for t in rep["tasks"].as_array().into_iter().flatten() {
                if hidden.contains(&t["task_id"].as_str().unwrap_or("")) {
                    continue;
                }
                for g in t["graders"].as_array().into_iter().flatten() {
                    if g["status"] == "fail" && hints.len() < 4 {
                        hints.push(format!(
                            "Task “{}”: {}",
                            t["task_id"].as_str().unwrap_or(""),
                            g["detail"].as_str().unwrap_or("")
                        ));
                    }
                }
            }
            if let Some(r) = rep["routing"]["cases"].as_array()
                && let Some(miss) = r.iter().find(|c| c["correct"] == false)
            {
                hints.push(format!(
                        "Routing: for “{}” the router chose {}. Make your description say when to use the skill, and when not to.",
                        miss["prompt"].as_str().unwrap_or(""),
                        miss["chosen"].as_str().unwrap_or("")
                    ));
            }
        }
    }
    if hints.is_empty() {
        // No attempt yet: point at the brief's "watch out for" list.
        hints.extend(
            c.brief
                .lines()
                .filter(|l| l.trim_start().starts_with("- "))
                .take(2)
                .map(|l| format!("From the brief: {}", l.trim_start_matches(['-', ' ']))),
        );
    }
    if hints.is_empty() {
        hints.push(
            "Read the visible tasks closely: what exact output format do the checks expect?".into(),
        );
    }
    Ok(Json(json!({"hints": hints})))
}

/// `POST /v1/coach/end`
pub async fn coach_end(State(state): State<AppState>, caller: Caller) -> ApiResult<Json<Value>> {
    sqlx::query("UPDATE coach_sessions SET ended_at = $1 WHERE user_id = $2 AND ended_at IS NULL")
        .bind(db::now())
        .bind(&caller.user_id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({"status": "ended"})))
}
