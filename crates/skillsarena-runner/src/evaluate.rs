//! Run a skill against a challenge, grade everything, score it.

use crate::judge::Judge;
use crate::llm::LlmClient;
use crate::routing::{self, RoutingReport};
use crate::{Runner, SkillFiles, TaskContext, TaskRun};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use skillsarena_core::challenge::{Challenge, GraderType, RunnerKind, TaskSpec};
use skillsarena_core::grader::{self, GraderOutcome};
use skillsarena_core::scoring::{self, RunOutcome, TaskOutcome};
use skillsarena_core::skill::{self, SkillCheck};
use std::sync::Arc;

/// The runners an instance (or the CLI) has configured.
#[derive(Clone, Default)]
pub struct Runners {
    pub llm: Option<Arc<dyn Runner>>,
    pub agent: Option<Arc<dyn Runner>>,
    pub judge: Option<Arc<Judge>>,
    /// Model used for routing checks.
    pub router: Option<Arc<dyn LlmClient>>,
}

impl Runners {
    /// Which runner plays this challenge, or why none can.
    pub fn pick(
        &self,
        challenge: &Challenge,
        force: Option<RunnerKind>,
    ) -> Result<Arc<dyn Runner>, String> {
        let wants = match force {
            Some(k) => k,
            None if challenge.needs_agent() => RunnerKind::Agent,
            None => challenge.spec.runner.prefer,
        };
        if challenge.needs_agent() && wants == RunnerKind::Llm {
            return Err(format!(
                "{} needs the agent runner (it has command checks)",
                challenge.global_id()
            ));
        }
        let pick = match wants {
            RunnerKind::Agent => self.agent.clone(),
            RunnerKind::Llm => self.llm.clone(),
            RunnerKind::Any => self.llm.clone().or_else(|| self.agent.clone()),
        };
        pick.ok_or_else(|| match wants {
            RunnerKind::Agent => {
                "this challenge needs the agent runner, which isn't enabled on this instance"
                    .to_string()
            }
            _ => "no model is configured to run skills (set SKILLSARENA_LLM)".to_string(),
        })
    }

    /// Can this challenge be played here at all?
    pub fn can_play(&self, challenge: &Challenge) -> bool {
        self.pick(challenge, None).is_ok()
    }
}

#[derive(Debug, Clone)]
pub struct EvalOptions {
    /// Runs per task; scores average over samples.
    pub samples: u32,
    /// Tasks run at once.
    pub concurrency: usize,
    pub force: Option<RunnerKind>,
}

impl Default for EvalOptions {
    fn default() -> Self {
        Self {
            samples: 1,
            concurrency: 4,
            force: None,
        }
    }
}

/// Everything about one evaluated run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub challenge_id: String,
    pub challenge_hash: String,
    pub skill: SkillCheck,
    pub skill_sha256: String,
    pub runner_profile: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judge_model: Option<String>,
    pub tasks: Vec<TaskOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routing: Option<RoutingReport>,
    pub outcome: RunOutcome,
    pub tokens_in: u64,
    pub tokens_out: u64,
    /// Things worth telling the player that aren't failures.
    pub notes: Vec<String>,
}

/// Hash of a skill's full contents (SKILL.md and files), for caching and records.
pub fn skill_sha256(skill: &SkillFiles) -> String {
    let mut buf = skill.skill_md.as_bytes().to_vec();
    for (k, v) in &skill.files {
        buf.extend_from_slice(b"\0");
        buf.extend_from_slice(k.as_bytes());
        buf.extend_from_slice(b"\0");
        buf.extend_from_slice(v);
    }
    skillsarena_core::sha256_hex(&buf)
}

async fn grade(
    judge: Option<&Judge>,
    task: &TaskSpec,
    run: &TaskRun,
) -> (Vec<GraderOutcome>, u64, u64) {
    let mut outcomes = Vec::with_capacity(task.graders.len());
    let (mut tin, mut tout) = (0, 0);
    for (i, g) in task.graders.iter().enumerate() {
        let required = g.required.unwrap_or(true);
        if let Some(o) = run.runner_graded.get(&i) {
            outcomes.push(o.clone());
            continue;
        }
        if let Some(o) = grader::evaluate(g, &run.artifacts) {
            outcomes.push(o);
            continue;
        }
        match g.kind {
            GraderType::LlmJudge => match judge {
                Some(j) => {
                    let (o, i, t) = j
                        .grade(
                            &task.prompt,
                            g.rubric.as_deref().unwrap_or(""),
                            g.pass_at.unwrap_or(0.7),
                            required,
                            &run.artifacts,
                        )
                        .await;
                    tin += i;
                    tout += t;
                    outcomes.push(o);
                }
                None => outcomes.push(GraderOutcome::error(
                    "llm_judge",
                    required,
                    "no judge model is configured",
                )),
            },
            // The agent runner grades `command` itself; anything else here can't run it.
            _ => outcomes.push(GraderOutcome::error(
                g.kind.as_str(),
                required,
                "this runner can't run command checks",
            )),
        }
    }
    (outcomes, tin, tout)
}

/// Run and score. `Err` only when the challenge can't be played here at all
/// (no suitable runner); everything else is in the report.
pub async fn evaluate(
    runners: &Runners,
    challenge: &Challenge,
    skill_files: &SkillFiles,
    opts: &EvalOptions,
) -> Result<RunReport, String> {
    let check = skill::check(&skill_files.skill_md, &skill_files.files);
    let sha = skill_sha256(skill_files);
    let runner = runners.pick(challenge, opts.force)?;
    let mut report = RunReport {
        challenge_id: challenge.global_id(),
        challenge_hash: challenge.content_hash.clone(),
        skill: check.clone(),
        skill_sha256: sha,
        runner_profile: runner.profile(),
        judge_model: runners.judge.as_ref().map(|j| j.model_id()),
        tasks: vec![],
        routing: None,
        outcome: scoring::rejected(&check, String::new()),
        tokens_in: 0,
        tokens_out: 0,
        notes: vec![],
    };
    if let Err(reason) = scoring::gate(&challenge.spec, &check) {
        report.outcome = scoring::rejected(&check, reason);
        return Ok(report);
    }

    // Owned (index, sample) pairs: a closure taking references here trips
    // rustc's higher-ranked Send inference once the future is spawned.
    let samples = opts.samples.max(1);
    let jobs: Vec<(usize, u32)> = (0..challenge.spec.tasks.len())
        .flat_map(|i| (0..samples).map(move |s| (i, s)))
        .collect();
    let judge = runners.judge.clone();
    let results: Vec<TaskOutcome> = futures::stream::iter(jobs)
        .map(|(index, sample)| {
            let runner = runner.clone();
            let judge = judge.clone();
            async move {
                let task = &challenge.spec.tasks[index];
                let ctx = TaskContext {
                    challenge,
                    task,
                    skill: skill_files,
                    sample,
                };
                let run = runner.run_task(&ctx).await;
                let mut outcome = if let Some(e) = &run.error {
                    TaskOutcome::run_error(&task.id, sample, e.clone())
                } else if run.refused {
                    TaskOutcome::from_graders(
                        &task.id,
                        sample,
                        vec![GraderOutcome::fail(
                            "refusal",
                            true,
                            "the model declined the task",
                        )],
                    )
                } else {
                    let (graders, jin, jout) = grade(judge.as_deref(), task, &run).await;
                    let mut o = TaskOutcome::from_graders(&task.id, sample, graders);
                    o.tokens_in += jin;
                    o.tokens_out += jout;
                    o
                };
                outcome.tokens_in += run.tokens_in;
                outcome.tokens_out += run.tokens_out;
                outcome.latency_ms = run.latency_ms;
                outcome.excerpt = crate::excerpt(&run.artifacts.final_text, 2000);
                if run.skill_fired == Some(false) && outcome.error.is_none() {
                    outcome.excerpt =
                        format!("(the agent didn't invoke the skill)\n{}", outcome.excerpt);
                }
                outcome
            }
        })
        .buffered(opts.concurrency.max(1))
        .collect()
        .await;

    let routing_result = match (&challenge.spec.routing, &runners.router) {
        (None, _) => None,
        (Some(_), None) => {
            report
                .notes
                .push("routing wasn't checked: no router model is configured".into());
            None
        }
        (Some(_), Some(router)) => {
            match routing::check(router.as_ref(), challenge, skill_files).await {
                Ok(Some(r)) => {
                    let acc = r.accuracy();
                    report.tokens_in += r.tokens_in;
                    report.tokens_out += r.tokens_out;
                    report.routing = Some(r);
                    Some(Ok(acc))
                }
                Ok(None) => None,
                Err(e) => Some(Err(e)),
            }
        }
    };

    report.tokens_in += results.iter().map(|t| t.tokens_in).sum::<u64>();
    report.tokens_out += results.iter().map(|t| t.tokens_out).sum::<u64>();
    report.outcome = scoring::score(&challenge.spec, &check, &results, routing_result);
    report.tasks = results;
    Ok(report)
}
