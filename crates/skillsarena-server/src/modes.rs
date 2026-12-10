//! What happens after a run finishes, per mode.

use crate::state::AppState;
use crate::{db, ratings};
use skillsarena_core::Challenge;
use skillsarena_core::adaptive::CompetencyState;
use skillsarena_core::scoring::RunStatus;
use skillsarena_runner::RunReport;
use sqlx::Row;

pub async fn on_run_finished(
    state: &AppState,
    run_id: &str,
    kind: &str,
    user_id: Option<&str>,
    context: Option<&str>,
    challenge: &Challenge,
    report: &RunReport,
) -> anyhow::Result<()> {
    let status = report.outcome.status;
    let points = report.outcome.points;
    let correctness = report.outcome.breakdown.correctness;
    let competencies: Vec<String> = challenge.spec.competencies.clone();
    let difficulty = challenge.spec.difficulty;
    let user_id = user_id.map(str::to_string);
    let context = context.map(str::to_string);
    match (kind, user_id.as_deref()) {
        ("ladder", Some(uid)) if status == RunStatus::Scored => {
            let r = ratings::get(&state.db, "user", uid, "ladder").await?;
            let actual = points as f64 / 1000.0;
            let (new, delta) =
                skillsarena_core::elo::vs_challenge(r.rating as i32, r.games, difficulty, actual);
            // Ladder "wins" are runs that beat the expectation.
            let result = if delta > 0 {
                1.0
            } else if delta < 0 {
                0.0
            } else {
                0.5
            };
            ratings::apply(
                &state.db,
                "user",
                uid,
                "ladder",
                ratings::Change {
                    rating: new,
                    delta,
                    result,
                },
                run_id,
            )
            .await?;
        }
        ("coach", Some(uid)) if status != RunStatus::Void => {
            let credit = if status == RunStatus::Scored {
                correctness
            } else {
                0.0
            };
            for comp in &competencies {
                let row = sqlx::query("SELECT alpha, beta, attempts FROM player_competencies WHERE user_id = $1 AND competency = $2")
                    .bind(uid)
                    .bind(comp)
                    .fetch_optional(&state.db)
                    .await?;
                let mut s = row
                    .map(|r| CompetencyState {
                        competency: comp.clone(),
                        alpha: r.get("alpha"),
                        beta: r.get("beta"),
                        attempts: r.get("attempts"),
                    })
                    .unwrap_or_else(|| CompetencyState::new(comp));
                s.update(credit);
                sqlx::query(
                    "INSERT INTO player_competencies (user_id, competency, alpha, beta, attempts, updated_at) VALUES ($1, $2, $3, $4, $5, $6)
                     ON CONFLICT (user_id, competency) DO UPDATE SET alpha = $3, beta = $4, attempts = $5, updated_at = $6",
                )
                .bind(uid)
                .bind(comp)
                .bind(s.alpha)
                .bind(s.beta)
                .bind(s.attempts)
                .bind(db::now())
                .execute(&state.db)
                .await?;
            }
            if let Some(session) = context.as_deref() {
                let hints: i64 =
                    sqlx::query_scalar("SELECT hints_used FROM coach_sessions WHERE id = $1")
                        .bind(session)
                        .fetch_optional(&state.db)
                        .await?
                        .unwrap_or(0);
                let xp = skillsarena_core::adaptive::xp(
                    credit,
                    hints as u32,
                    50 + 25 * difficulty as u32,
                ) as i64;
                sqlx::query(
                    "UPDATE coach_sessions SET attempts = attempts + 1, xp = xp + $1 WHERE id = $2",
                )
                .bind(xp)
                .bind(session)
                .execute(&state.db)
                .await?;
            }
        }
        ("showdown", _) => crate::showdown::on_run_finished(state, context.as_deref()).await?,
        ("live", _) => {} // the live hub listens for the RunEvent
        _ => {}
    }
    Ok(())
}
