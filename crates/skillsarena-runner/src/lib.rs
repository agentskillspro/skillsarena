//! # skillsarena-runner
//!
//! Runs a skill against a challenge and grades it.
//!
//! - [`LlmApiRunner`] loads the skill into a model's context and asks it to do
//!   the task (Anthropic, OpenAI or any OpenAI-compatible server, so fully
//!   on-prem models work).
//! - [`AgentCliRunner`] installs the skill into a throwaway project and runs a
//!   real agent CLI (Claude Code) in a sandbox, then grades the files it wrote.
//! - [`Judge`] scores `llm_judge` graders; [`routing`] checks whether the
//!   skill fires when it should.
//! - [`evaluate`] puts it together and returns a scored [`RunReport`].

#![forbid(unsafe_code)]

pub mod agent;
pub mod judge;
pub mod llm;
pub mod llm_runner;
pub mod routing;
pub mod sandbox;

mod evaluate;

pub use agent::AgentCliRunner;
pub use evaluate::{EvalOptions, RunReport, Runners, evaluate, skill_sha256};
pub use judge::Judge;
pub use llm_runner::LlmApiRunner;

use async_trait::async_trait;
use skillsarena_core::challenge::{Challenge, RunnerKind, TaskSpec};
use skillsarena_core::grader::{Artifacts, GraderOutcome};
use std::collections::BTreeMap;

/// The skill being run: SKILL.md plus any files it ships.
#[derive(Debug, Clone)]
pub struct SkillFiles {
    pub name: String,
    pub skill_md: String,
    pub files: BTreeMap<String, Vec<u8>>,
}

impl SkillFiles {
    /// Build from SKILL.md text, taking the name from its frontmatter.
    pub fn from_skill_md(skill_md: &str, files: BTreeMap<String, Vec<u8>>) -> Self {
        let name = pruf_core::parse_skill(skill_md)
            .map(|s| s.name)
            .unwrap_or_else(|_| "skill".into());
        let name = if skillsarena_core::name::validate_skill_name(&name).is_ok() {
            name
        } else {
            "skill".into()
        };
        Self {
            name,
            skill_md: skill_md.into(),
            files,
        }
    }
}

/// What a runner needs for one task.
pub struct TaskContext<'a> {
    pub challenge: &'a Challenge,
    pub task: &'a TaskSpec,
    pub skill: &'a SkillFiles,
    pub sample: u32,
}

/// What one task run produced.
#[derive(Debug, Clone, Default)]
pub struct TaskRun {
    pub artifacts: Artifacts,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub latency_ms: u64,
    /// The run failed (timeout, provider error, sandbox error): the task is an error.
    pub error: Option<String>,
    /// The model refused: the task fails (the skill led there), it isn't an error.
    pub refused: bool,
    /// Agent runner only: did the agent actually invoke the skill?
    pub skill_fired: Option<bool>,
    /// Outcomes of graders the runner evaluated itself (`command`), by index.
    pub runner_graded: BTreeMap<usize, GraderOutcome>,
}

/// Something that can run a skill on a task.
#[async_trait]
pub trait Runner: Send + Sync {
    fn kind(&self) -> RunnerKind;
    /// e.g. `llm:anthropic/claude-opus-5-5` or `agent:claude-code(anthropic/…)`.
    /// Recorded with results, and part of the result-cache key.
    fn profile(&self) -> String;
    async fn run_task(&self, ctx: &TaskContext<'_>) -> TaskRun;
}

/// Cut a reply down for display.
pub fn excerpt(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(max_chars).collect::<String>())
    }
}

/// Remove secrets from text before storing or showing it: configured secret
/// values plus anything shaped like a skillsarena or AgentSkillsPro token.
pub fn redact(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for s in secrets.iter().filter(|s| s.len() >= 8) {
        out = out.replace(s.as_str(), "[redacted]");
    }
    for prefix in ["sak_", "sas_", "sarun_", "aspk_", "asps_", "sk-ant-", "sk-"] {
        let mut result = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(i) = rest.find(prefix) {
            let after = &rest[i + prefix.len()..];
            let len = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .count();
            result.push_str(&rest[..i]);
            if len >= 12 {
                result.push_str("[redacted]");
                rest = &after[len..];
            } else {
                result.push_str(prefix);
                rest = after;
            }
        }
        result.push_str(rest);
        out = result;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_tokens_and_secrets() {
        let t = "key sak_ABCDEFGHIJKLMNOP and sk-ant-api03-xxxxxxxxxxxxxxxx and hunter2hunter2 but not sk-1";
        let r = redact(t, &["hunter2hunter2".into()]);
        assert!(!r.contains("ABCDEFGHIJKLMNOP"));
        assert!(!r.contains("api03"));
        assert!(!r.contains("hunter2hunter2"));
        assert!(r.contains("sk-1"));
    }
}
