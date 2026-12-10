//! The run queue. Every submission is a `runs` row; a bounded pool of workers
//! evaluates them. Runs left `running` by a restart are re-queued at boot.
//! Identical work (same skill, challenge, runner and samples) is served from
//! `result_cache` instead of being run again.

use crate::db;
use crate::state::AppState;
use serde::Serialize;
use skillsarena_core::scoring::RunStatus;
use skillsarena_runner::{EvalOptions, RunReport, SkillFiles, evaluate};
use sqlx::Row;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tokio::sync::{Semaphore, mpsc};

/// Broadcast when a run finishes (live matches and the UI listen).
#[derive(Debug, Clone, Serialize)]
pub struct RunEvent {
    pub run_id: String,
    pub user_id: Option<String>,
    pub kind: String,
    pub context: Option<String>,
    pub challenge_id: String,
    pub outcome: Option<String>,
    pub points: Option<i64>,
}

#[derive(Clone)]
pub struct Jobs {
    tx: mpsc::UnboundedSender<String>,
    rx: Arc<Mutex<Option<mpsc::UnboundedReceiver<String>>>>,
}

impl Default for Jobs {
    fn default() -> Self {
        Self::new()
    }
}

impl Jobs {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            tx,
            rx: Arc::new(Mutex::new(Some(rx))),
        }
    }

    pub fn enqueue(&self, run_id: &str) {
        let _ = self.tx.send(run_id.to_string());
    }
}

/// Start the workers (once).
pub async fn start(state: AppState) -> anyhow::Result<()> {
    let Some(mut rx) = state.jobs.rx.lock().expect("jobs lock").take() else {
        return Ok(());
    };
    let n = sqlx::query(
        "UPDATE runs SET status = 'queued', started_at = NULL WHERE status = 'running'",
    )
    .execute(&state.db)
    .await?
    .rows_affected();
    if n > 0 {
        tracing::info!(runs = n, "re-queued runs interrupted by a restart");
    }
    let queued: Vec<String> =
        sqlx::query_scalar("SELECT id FROM runs WHERE status = 'queued' ORDER BY created_at")
            .fetch_all(&state.db)
            .await?;
    for id in queued {
        state.jobs.enqueue(&id);
    }
    let permits = Arc::new(Semaphore::new(state.cfg.max_concurrent_runs));
    tokio::spawn(async move {
        while let Some(run_id) = rx.recv().await {
            let permit = permits
                .clone()
                .acquire_owned()
                .await
                .expect("semaphore open");
            let state = state.clone();
            tokio::spawn(async move {
                if let Err(e) = process(&state, &run_id).await {
                    tracing::error!(run = %run_id, error = %e, "run failed");
                    let _ = sqlx::query("UPDATE runs SET status = 'error', error = $1, finished_at = $2 WHERE id = $3")
                        .bind(e.to_string())
                        .bind(db::now())
                        .bind(&run_id)
                        .execute(&state.db)
                        .await;
                }
                drop(permit);
            });
        }
    });
    Ok(())
}

/// The skill a run uses: its own SKILL.md text, or a published version's bundle.
pub async fn skill_files(
    state: &AppState,
    skill_md: &str,
    version_id: Option<&str>,
) -> anyhow::Result<SkillFiles> {
    if let Some(vid) = version_id {
        let key: Option<String> =
            sqlx::query_scalar("SELECT storage_key FROM skill_versions WHERE id = $1")
                .bind(vid)
                .fetch_optional(&state.db)
                .await?;
        if let Some(key) = key
            && let Some(bytes) = state.storage.get(&key).await?
        {
            let b = skillsarena_core::bundle::unpack(&bytes, true)?;
            return Ok(SkillFiles::from_skill_md(&b.skill_md, b.files));
        }
        anyhow::bail!("the published skill's bundle is missing from storage");
    }
    Ok(SkillFiles::from_skill_md(skill_md, BTreeMap::new()))
}

fn cache_key(
    skill_sha: &str,
    challenge_hash: &str,
    profile: &str,
    judge: Option<&str>,
    samples: i64,
) -> String {
    db::hash_secret(&format!(
        "v1\0{skill_sha}\0{challenge_hash}\0{profile}\0{}\0{samples}",
        judge.unwrap_or("")
    ))
}

async fn process(state: &AppState, run_id: &str) -> anyhow::Result<()> {
    let row = sqlx::query("SELECT kind, user_id, challenge_id, challenge_hash, skill_version_id, skill_md, context, samples, status FROM runs WHERE id = $1")
        .bind(run_id)
        .fetch_optional(&state.db)
        .await?;
    let Some(row) = row else { return Ok(()) };
    if row.get::<String, _>("status") != "queued" {
        return Ok(());
    }
    sqlx::query("UPDATE runs SET status = 'running', started_at = $1 WHERE id = $2")
        .bind(db::now())
        .bind(run_id)
        .execute(&state.db)
        .await?;
    let kind: String = row.get("kind");
    let user_id: Option<String> = row.get("user_id");
    let challenge_id: String = row.get("challenge_id");
    let context: Option<String> = row.get("context");
    let samples: i64 = row.get("samples");

    let challenges = state.challenges();
    let Some(challenge) = challenges.get(&challenge_id) else {
        anyhow::bail!("the challenge {challenge_id} is no longer available");
    };
    if challenge.content_hash != row.get::<String, _>("challenge_hash") {
        anyhow::bail!("the challenge changed after this run was submitted; submit again");
    }
    let skill = skill_files(
        state,
        &row.get::<String, _>("skill_md"),
        row.get::<Option<String>, _>("skill_version_id").as_deref(),
    )
    .await?;
    let sha = skillsarena_runner::skill_sha256(&skill);
    let runner = state
        .runners
        .pick(challenge, None)
        .map_err(anyhow::Error::msg)?;
    let judge = state.runners.judge.as_ref().map(|j| j.model_id());
    let key = cache_key(
        &sha,
        &challenge.content_hash,
        &runner.profile(),
        judge.as_deref(),
        samples,
    );

    let cached: Option<String> =
        sqlx::query_scalar("SELECT report_json FROM result_cache WHERE key = $1")
            .bind(&key)
            .fetch_optional(&state.db)
            .await?;
    let (report_json, cached_hit): (serde_json::Value, bool) = match cached {
        Some(j) => (serde_json::from_str(&j)?, true),
        None => {
            let opts = EvalOptions {
                samples: samples.max(1) as u32,
                ..Default::default()
            };
            let report = evaluate(&state.runners, challenge, &skill, &opts)
                .await
                .map_err(anyhow::Error::msg)?;
            let v = serde_json::to_value(&report)?;
            // Void runs are retried next time; only real results are cached.
            if report.outcome.status != RunStatus::Void {
                sqlx::query("INSERT INTO result_cache (key, report_json, created_at) VALUES ($1, $2, $3) ON CONFLICT (key) DO NOTHING")
                    .bind(&key)
                    .bind(v.to_string())
                    .bind(db::now())
                    .execute(&state.db)
                    .await?;
            }
            (v, false)
        }
    };
    let report: RunReport = serde_json::from_value(report_json.clone())
        .map_err(|e| anyhow::anyhow!("stored report: {e}"))?;
    let outcome = match report.outcome.status {
        RunStatus::Scored => "scored",
        RunStatus::Rejected => "rejected",
        RunStatus::Void => "void",
    };
    let points = report.outcome.points as i64;
    let (tin, tout) = if cached_hit {
        (0, 0)
    } else {
        (report.tokens_in as i64, report.tokens_out as i64)
    };
    sqlx::query(
        "UPDATE runs SET outcome = $1, points = $2, runner_profile = $3, report_json = $4, tokens_in = $5, tokens_out = $6,
         skill_sha256 = $7, finished_at = $8 WHERE id = $9",
    )
    .bind(outcome)
    .bind(points)
    .bind(&report.runner_profile)
    .bind(report_json.to_string())
    .bind(tin)
    .bind(tout)
    .bind(&sha)
    .bind(db::now())
    .bind(run_id)
    .execute(&state.db)
    .await?;
    if tin + tout > 0 {
        crate::budget::record(state, user_id.as_deref(), (tin + tout) as u64).await?;
    }

    // Ratings, competencies and Showdown first, then `done`: anyone polling
    // the run sees its effects as soon as they see it finished.
    if let Err(e) = crate::modes::on_run_finished(
        state,
        run_id,
        &kind,
        user_id.as_deref(),
        context.as_deref(),
        challenge,
        &report,
    )
    .await
    {
        tracing::error!(run = %run_id, error = %e, "post-run bookkeeping failed");
    }
    sqlx::query("UPDATE runs SET status = 'done' WHERE id = $1")
        .bind(run_id)
        .execute(&state.db)
        .await?;
    let _ = state.events.send(RunEvent {
        run_id: run_id.to_string(),
        user_id,
        kind,
        context,
        challenge_id,
        outcome: Some(outcome.to_string()),
        points: Some(points),
    });
    Ok(())
}
