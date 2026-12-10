//! Showdown: published skills compete on suites of challenges.
//!
//! Entering a skill version runs it on every challenge in the suite
//! (`SKILLSARENA_SHOWDOWN_SAMPLES` samples each, so one lucky reply doesn't
//! decide anything). When all its runs are in, its suite score is the mean of
//! its points, and it plays a rated game against up to 8 nearby-rated skills
//! already in the suite. Games compare stored scores, so pairing costs no
//! model calls. Ratings belong to the skill (`@handle/name`), not a version.

use crate::db;
use crate::state::AppState;
use skillsarena_core::challenge::Mode;
use skillsarena_core::elo::Outcome;
use sqlx::Row;

/// Scores within 2% of each other are a draw.
const DRAW_MARGIN: f64 = 0.02;
const OPPONENTS: usize = 8;

/// Suite ids for challenge-backed suites: `<pack>.<id>`.
pub fn suite_id_for(challenge_id: &str) -> String {
    challenge_id.replace('/', ".")
}

pub fn arena(suite: &str) -> String {
    format!("showdown:{suite}")
}

/// The first prose paragraph of a brief (no headings, lists or code), for previews.
pub fn first_paragraph(brief: &str) -> String {
    let p = brief
        .split("\n\n")
        .map(str::trim)
        .find(|p| {
            !p.is_empty()
                && !p.starts_with('#')
                && !p.starts_with("```")
                && !p.starts_with('-')
                && !p.ends_with(':')
        })
        .unwrap_or("");
    let p = p.split_whitespace().collect::<Vec<_>>().join(" ");
    if p.chars().count() > 300 {
        format!("{}…", p.chars().take(299).collect::<String>())
    } else {
        p
    }
}

/// One suite per Showdown challenge, created on first boot (admins can add
/// multi-challenge suites and disable any).
pub async fn seed_suites(state: &AppState) -> anyhow::Result<()> {
    let challenges = state.challenges();
    for c in challenges.in_mode(Mode::Showdown) {
        sqlx::query("INSERT INTO showdown_suites (id, title, description, challenge_ids, enabled, created_at) VALUES ($1, $2, $3, $4, 1, $5) ON CONFLICT (id) DO NOTHING")
            .bind(suite_id_for(&c.global_id()))
            .bind(&c.spec.title)
            .bind(first_paragraph(&c.brief))
            .bind(serde_json::to_string(&vec![c.global_id()])?)
            .bind(db::now())
            .execute(&state.db)
            .await?;
    }
    Ok(())
}

pub async fn suite_challenges(
    state: &AppState,
    suite: &str,
) -> anyhow::Result<Option<(bool, Vec<String>)>> {
    let row = sqlx::query("SELECT enabled, challenge_ids FROM showdown_suites WHERE id = $1")
        .bind(suite)
        .fetch_optional(&state.db)
        .await?;
    Ok(row.map(|r| {
        (
            r.get::<i64, _>("enabled") != 0,
            serde_json::from_str(&r.get::<String, _>("challenge_ids")).unwrap_or_default(),
        )
    }))
}

/// Enter a published skill version in a suite; queues its runs.
pub async fn enter(
    state: &AppState,
    suite: &str,
    skill_id: &str,
    version_id: &str,
    owner_id: &str,
) -> Result<usize, String> {
    if !state.cfg.showdown_enabled {
        return Err("Showdown is turned off on this arena".into());
    }
    let (enabled, ids) = suite_challenges(state, suite)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("there's no suite `{suite}`"))?;
    if !enabled {
        return Err(format!("the suite `{suite}` is closed"));
    }
    let challenges = state.challenges();
    let mut playable = Vec::new();
    for id in &ids {
        let c = challenges
            .get(id)
            .ok_or_else(|| format!("the suite's challenge {id} isn't loaded"))?;
        if !state.runners.can_play(c) {
            return Err(format!("{id} can't run on this arena (no suitable runner)"));
        }
        playable.push(c);
    }
    if playable.is_empty() {
        return Err("the suite has no challenges".into());
    }
    let now = db::now();
    sqlx::query(
        "INSERT INTO showdown_entries (suite_id, skill_id, skill_version_id, status, score, updated_at) VALUES ($1, $2, $3, 'pending', NULL, $4)
         ON CONFLICT (suite_id, skill_id) DO UPDATE SET skill_version_id = $3, status = 'pending', score = NULL, updated_at = $4",
    )
    .bind(suite)
    .bind(skill_id)
    .bind(version_id)
    .bind(&now)
    .execute(&state.db)
    .await
    .map_err(|e| e.to_string())?;
    let skill_md: String = sqlx::query_scalar("SELECT skill_md FROM skill_versions WHERE id = $1")
        .bind(version_id)
        .fetch_one(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    let ctx = format!("{suite}|{skill_id}|{version_id}");
    for c in playable {
        let run_id = db::id("run");
        sqlx::query(
            "INSERT INTO runs (id, kind, user_id, challenge_id, challenge_hash, skill_version_id, skill_sha256, skill_md, context, samples, status, created_at)
             VALUES ($1, 'showdown', $2, $3, $4, $5, '', $6, $7, $8, 'queued', $9)",
        )
        .bind(&run_id)
        .bind(owner_id)
        .bind(c.global_id())
        .bind(&c.content_hash)
        .bind(version_id)
        .bind(&skill_md)
        .bind(&ctx)
        .bind(state.cfg.showdown_samples as i64)
        .bind(&now)
        .execute(&state.db)
        .await
        .map_err(|e| e.to_string())?;
        state.jobs.enqueue(&run_id);
    }
    Ok(ids.len())
}

pub async fn on_run_finished(state: &AppState, context: Option<&str>) -> anyhow::Result<()> {
    let Some(ctx) = context.map(str::to_string) else {
        return Ok(());
    };
    let ctx = ctx.as_str();
    let mut parts = ctx.splitn(3, '|');
    let (Some(suite), Some(skill_id), Some(version_id)) =
        (parts.next(), parts.next(), parts.next())
    else {
        return Ok(());
    };
    let runs = sqlx::query(
        "SELECT status, outcome, points FROM runs WHERE kind = 'showdown' AND context = $1",
    )
    .bind(ctx)
    .fetch_all(&state.db)
    .await?;
    // Finished = has an outcome (the run calling us isn't marked `done` yet) or errored.
    if runs.iter().any(|r| {
        r.get::<Option<String>, _>("outcome").is_none() && r.get::<String, _>("status") != "error"
    }) {
        return Ok(()); // still running
    }
    let void = runs.iter().any(|r| {
        r.get::<String, _>("status") == "error"
            || r.get::<Option<String>, _>("outcome").as_deref() == Some("void")
    });
    let score = if void || runs.is_empty() {
        None
    } else {
        Some(
            runs.iter()
                .map(|r| r.get::<Option<i64>, _>("points").unwrap_or(0) as f64)
                .sum::<f64>()
                / runs.len() as f64
                / 1000.0,
        )
    };
    // Exactly one finisher moves the entry on (and pairs it).
    let moved = sqlx::query("UPDATE showdown_entries SET status = $1, score = $2, updated_at = $3 WHERE suite_id = $4 AND skill_id = $5 AND skill_version_id = $6 AND status = 'pending'")
        .bind(if score.is_some() { "scored" } else { "void" })
        .bind(score)
        .bind(db::now())
        .bind(suite)
        .bind(skill_id)
        .bind(version_id)
        .execute(&state.db)
        .await?
        .rows_affected();
    let Some(score) = score else { return Ok(()) };
    if moved == 0 {
        return Ok(());
    }
    pair(state, suite, skill_id, version_id, score).await
}

async fn pair(
    state: &AppState,
    suite: &str,
    skill_id: &str,
    version_id: &str,
    score: f64,
) -> anyhow::Result<()> {
    let arena = arena(suite);
    let me = crate::ratings::get(&state.db, "skill", skill_id, &arena).await?;
    let others = sqlx::query(
        "SELECT e.skill_id, e.skill_version_id, e.score, COALESCE(r.rating, $1) AS rating FROM showdown_entries e
         LEFT JOIN ratings r ON r.subject_type = 'skill' AND r.subject_id = e.skill_id AND r.arena = $2
         WHERE e.suite_id = $3 AND e.status = 'scored' AND e.skill_id <> $4",
    )
    .bind(skillsarena_core::elo::INITIAL_RATING as i64)
    .bind(&arena)
    .bind(suite)
    .bind(skill_id)
    .fetch_all(&state.db)
    .await?;
    let mut others: Vec<(String, String, f64, i64)> = others
        .iter()
        .map(|r| {
            (
                r.get("skill_id"),
                r.get("skill_version_id"),
                r.get::<Option<f64>, _>("score").unwrap_or(0.0),
                r.get("rating"),
            )
        })
        .collect();
    others.sort_by_key(|o| (o.3 - me.rating).abs());
    others.truncate(OPPONENTS);
    for (other, other_version, other_score, _) in others {
        let outcome = Outcome::compare(score, other_score, DRAW_MARGIN);
        let match_id = db::id("sdm");
        let (da, db_) = crate::ratings::pairwise(
            &state.db, "skill", skill_id, &other, &arena, outcome, &match_id,
        )
        .await?;
        sqlx::query(
            "INSERT INTO showdown_matches (id, suite_id, a_skill, b_skill, a_version, b_version, a_score, b_score, outcome, a_delta, b_delta, at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(&match_id)
        .bind(suite)
        .bind(skill_id)
        .bind(&other)
        .bind(version_id)
        .bind(&other_version)
        .bind(score)
        .bind(other_score)
        .bind(match outcome {
            Outcome::AWins => "a",
            Outcome::BWins => "b",
            Outcome::Draw => "draw",
        })
        .bind(da as i64)
        .bind(db_ as i64)
        .bind(db::now())
        .execute(&state.db)
        .await?;
    }
    Ok(())
}
