//! Turning task results into points.
//!
//! ```text
//! gate      pruf lint must say the skill loads, and it must fit budget.skill_tokens
//! C         correctness: weighted task results (a passed task = 1, a failed one ≤ 0.5)
//! R         routing: share of routing prompts sent to the right skill (only if the challenge has routing)
//! E         efficiency: run tokens against budget.run_tokens and skill size against budget.skill_tokens
//! Q         quality: pruf's lint score / 100
//! points    round(1000 × Σ wᵢ·componentᵢ / Σ wᵢ), and 0 whenever C is 0
//! ```
//!
//! Any grader or runner error makes the run **void**: it's shown to the player
//! but earns nothing and never moves a rating. Nothing passes because a check
//! failed to run.

use crate::challenge::ChallengeSpec;
use crate::grader::{GraderOutcome, GraderStatus};
use crate::skill::SkillCheck;
use serde::{Deserialize, Serialize};

/// The outcome of one task (one sample).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskOutcome {
    pub task_id: String,
    pub sample: u32,
    pub status: TaskStatus,
    /// 0–1.
    pub score: f64,
    pub graders: Vec<GraderOutcome>,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub latency_ms: u64,
    /// The start of the agent's reply, for display.
    pub excerpt: String,
    /// Set when the run itself failed (timeout, provider error) or a grader errored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pass,
    Fail,
    Error,
}

impl TaskOutcome {
    /// Combine grader outcomes into a task outcome.
    pub fn from_graders(task_id: &str, sample: u32, graders: Vec<GraderOutcome>) -> Self {
        let errored = graders.iter().find(|g| g.status == GraderStatus::Error);
        let all_required_pass = graders
            .iter()
            .filter(|g| g.required)
            .all(|g| g.status == GraderStatus::Pass);
        let mean = if graders.is_empty() {
            0.0
        } else {
            graders.iter().map(|g| g.score).sum::<f64>() / graders.len() as f64
        };
        let (status, score, error) = match errored {
            Some(g) => (
                TaskStatus::Error,
                0.0,
                Some(format!("{} grader couldn't run: {}", g.kind, g.detail)),
            ),
            // No graders can't happen in a validated challenge; never pass it.
            None if graders.is_empty() => (TaskStatus::Fail, 0.0, None),
            None if all_required_pass => (TaskStatus::Pass, 1.0, None),
            None => (TaskStatus::Fail, (mean * 0.5).min(0.5), None),
        };
        Self {
            task_id: task_id.into(),
            sample,
            status,
            score,
            graders,
            tokens_in: 0,
            tokens_out: 0,
            latency_ms: 0,
            excerpt: String::new(),
            error,
        }
    }

    /// A task whose run failed before grading.
    pub fn run_error(task_id: &str, sample: u32, error: impl Into<String>) -> Self {
        Self {
            task_id: task_id.into(),
            sample,
            status: TaskStatus::Error,
            score: 0.0,
            graders: vec![],
            tokens_in: 0,
            tokens_out: 0,
            latency_ms: 0,
            excerpt: String::new(),
            error: Some(error.into()),
        }
    }
}

/// The scored result of a whole run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RunOutcome {
    pub status: RunStatus,
    pub points: u32,
    pub breakdown: ScoreBreakdown,
    /// Why the run was rejected or void.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// Scored normally.
    Scored,
    /// The skill failed the gate (doesn't load, or over budget). Nothing ran.
    Rejected,
    /// Something failed to run or grade. No points, no rating change.
    Void,
}

/// The four components, each 0–1, plus counts.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ScoreBreakdown {
    pub correctness: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routing: Option<f64>,
    pub efficiency: f64,
    pub quality: f64,
    pub tasks_passed: u32,
    pub tasks_total: u32,
    pub skill_tokens: u32,
    pub run_tokens: u64,
}

/// Check the gate. `Err` carries the reason a skill is rejected.
pub fn gate(spec: &ChallengeSpec, skill: &SkillCheck) -> Result<(), String> {
    if !skill.valid {
        let first = skill
            .errors
            .first()
            .map(|e| format!(" ({}: {})", e.code, e.message))
            .unwrap_or_default();
        return Err(format!("the skill wouldn't load in Claude Code{first}"));
    }
    if skill.skill_tokens > spec.budget.skill_tokens {
        return Err(format!(
            "the skill is {} tokens; this challenge allows {}",
            skill.skill_tokens, spec.budget.skill_tokens
        ));
    }
    Ok(())
}

/// A rejected run (failed the gate).
pub fn rejected(skill: &SkillCheck, reason: String) -> RunOutcome {
    RunOutcome {
        status: RunStatus::Rejected,
        points: 0,
        breakdown: ScoreBreakdown {
            quality: skill.quality as f64 / 100.0,
            skill_tokens: skill.skill_tokens,
            ..Default::default()
        },
        reason: Some(reason),
    }
}

/// Score a run. `tasks` may hold several samples per task; samples are
/// averaged. `routing` is the share of routing prompts routed correctly, or
/// `None` when the challenge has no routing checks.
pub fn score(
    spec: &ChallengeSpec,
    skill: &SkillCheck,
    tasks: &[TaskOutcome],
    routing: Option<Result<f64, String>>,
) -> RunOutcome {
    if let Err(reason) = gate(spec, skill) {
        return rejected(skill, reason);
    }
    let run_tokens: u64 = tasks.iter().map(|t| t.tokens_in + t.tokens_out).sum();

    let mut breakdown = ScoreBreakdown {
        quality: skill.quality as f64 / 100.0,
        skill_tokens: skill.skill_tokens,
        run_tokens,
        tasks_total: spec.tasks.len() as u32,
        ..Default::default()
    };

    let void = |reason: String, breakdown: ScoreBreakdown| RunOutcome {
        status: RunStatus::Void,
        points: 0,
        breakdown,
        reason: Some(reason),
    };

    if let Some(t) = tasks.iter().find(|t| t.status == TaskStatus::Error) {
        return void(
            format!(
                "task {}: {}",
                t.task_id,
                t.error.clone().unwrap_or_else(|| "error".into())
            ),
            breakdown,
        );
    }
    // Every task must have a result; a missing one would otherwise score as absent.
    for task in &spec.tasks {
        if !tasks.iter().any(|t| t.task_id == task.id) {
            return void(format!("task {} has no result", task.id), breakdown);
        }
    }
    let routing = match routing {
        Some(Err(e)) => return void(format!("routing check couldn't run: {e}"), breakdown),
        Some(Ok(r)) => Some(r.clamp(0.0, 1.0)),
        None => None,
    };

    let mut weighted = 0.0;
    let mut weights = 0.0;
    let mut passed = 0;
    for task in &spec.tasks {
        let outcomes: Vec<_> = tasks.iter().filter(|t| t.task_id == task.id).collect();
        let mean = outcomes.iter().map(|t| t.score).sum::<f64>() / outcomes.len() as f64;
        // A task "passes" overall when a majority of its samples pass.
        let pass_count = outcomes
            .iter()
            .filter(|t| t.status == TaskStatus::Pass)
            .count();
        if pass_count * 2 > outcomes.len() {
            passed += 1;
        }
        weighted += task.weight * mean;
        weights += task.weight;
    }
    breakdown.correctness = if weights > 0.0 {
        weighted / weights
    } else {
        0.0
    };
    breakdown.tasks_passed = passed;
    breakdown.routing = routing;

    let task_runs = tasks.len().max(1) as f64;
    let per_task_tokens = run_tokens as f64 / task_runs;
    let run_part =
        (1.0 - per_task_tokens / (2.0 * spec.budget.run_tokens.max(1) as f64)).clamp(0.0, 1.0);
    let size_part =
        1.0 - 0.5 * (skill.skill_tokens as f64 / spec.budget.skill_tokens.max(1) as f64).min(1.0);
    breakdown.efficiency = (run_part + size_part) / 2.0;

    let w = &spec.scoring;
    let mut total = w.correctness * breakdown.correctness
        + w.efficiency * breakdown.efficiency
        + w.quality * breakdown.quality;
    let mut wsum = w.correctness + w.efficiency + w.quality;
    if let Some(r) = routing {
        total += w.routing * r;
        wsum += w.routing;
    }
    let points = if breakdown.correctness <= 0.0 || wsum <= 0.0 {
        0
    } else {
        (1000.0 * total / wsum).round() as u32
    };

    RunOutcome {
        status: RunStatus::Scored,
        points: points.min(1000),
        breakdown,
        reason: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::challenge::{GraderSpec, TaskSpec};
    use crate::grader::GraderOutcome;

    fn spec(n: usize) -> ChallengeSpec {
        let yaml = "id: x\ntitle: X\ndifficulty: 2\ntasks: []\n";
        let mut s: ChallengeSpec = serde_yaml::from_str(yaml).unwrap();
        s.tasks = (0..n)
            .map(|i| TaskSpec {
                id: format!("t{i}"),
                prompt: "p".into(),
                files: vec![],
                hidden: false,
                weight: 1.0,
                graders: vec![GraderSpec::default()],
            })
            .collect();
        s
    }

    fn skill(valid: bool, tokens: u32) -> SkillCheck {
        SkillCheck {
            name: "s".into(),
            description: "d".into(),
            version: None,
            valid,
            quality: 80,
            skill_tokens: tokens,
            errors: vec![],
            warnings: vec![],
        }
    }

    fn pass(id: &str) -> TaskOutcome {
        TaskOutcome::from_graders(id, 0, vec![GraderOutcome::pass("contains", true, "ok")])
    }
    fn fail(id: &str) -> TaskOutcome {
        TaskOutcome::from_graders(id, 0, vec![GraderOutcome::fail("contains", true, "no")])
    }

    #[test]
    fn all_pass_scores_high() {
        let o = score(&spec(2), &skill(true, 200), &[pass("t0"), pass("t1")], None);
        assert_eq!(o.status, RunStatus::Scored);
        assert_eq!(o.breakdown.tasks_passed, 2);
        assert!(o.points > 800, "{}", o.points);
    }

    #[test]
    fn nothing_correct_is_zero() {
        let o = score(&spec(1), &skill(true, 200), &[fail("t0")], Some(Ok(1.0)));
        assert_eq!(o.points, 0);
    }

    #[test]
    fn gate_rejects_invalid_and_oversized() {
        assert_eq!(
            score(&spec(1), &skill(false, 10), &[pass("t0")], None).status,
            RunStatus::Rejected
        );
        let o = score(&spec(1), &skill(true, 5000), &[pass("t0")], None);
        assert_eq!(o.status, RunStatus::Rejected);
        assert!(o.reason.unwrap().contains("5000 tokens"));
    }

    #[test]
    fn errors_void_the_run_never_pass() {
        let err = TaskOutcome::from_graders(
            "t1",
            0,
            vec![
                GraderOutcome::pass("contains", true, ""),
                GraderOutcome::error("llm_judge", false, "judge down"),
            ],
        );
        assert_eq!(err.status, TaskStatus::Error);
        let o = score(&spec(2), &skill(true, 100), &[pass("t0"), err], None);
        assert_eq!(o.status, RunStatus::Void);
        assert_eq!(o.points, 0);
        assert!(o.reason.unwrap().contains("judge down"));
        let o = score(
            &spec(1),
            &skill(true, 100),
            &[pass("t0")],
            Some(Err("timeout".into())),
        );
        assert_eq!(o.status, RunStatus::Void);
    }

    #[test]
    fn missing_task_result_is_void() {
        assert_eq!(
            score(&spec(2), &skill(true, 100), &[pass("t0")], None).status,
            RunStatus::Void
        );
    }

    #[test]
    fn routing_counts_when_present() {
        let good = score(&spec(1), &skill(true, 100), &[pass("t0")], Some(Ok(1.0)));
        let bad = score(&spec(1), &skill(true, 100), &[pass("t0")], Some(Ok(0.0)));
        assert!(good.points > bad.points);
        assert_eq!(bad.breakdown.routing, Some(0.0));
    }

    #[test]
    fn samples_average_and_majority_pass() {
        let mut a = pass("t0");
        let mut b = fail("t0");
        let mut c = pass("t0");
        a.sample = 0;
        b.sample = 1;
        c.sample = 2;
        let o = score(&spec(1), &skill(true, 100), &[a, b, c], None);
        assert_eq!(o.breakdown.tasks_passed, 1);
        assert!(o.breakdown.correctness < 1.0 && o.breakdown.correctness > 0.6);
    }

    #[test]
    fn smaller_skills_and_cheaper_runs_are_more_efficient() {
        let small = score(&spec(1), &skill(true, 100), &[pass("t0")], None);
        let big = score(&spec(1), &skill(true, 1900), &[pass("t0")], None);
        assert!(small.breakdown.efficiency > big.breakdown.efficiency);
    }
}
