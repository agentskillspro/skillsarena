//! The `CHALLENGE.md` frontmatter schema.
//!
//! Every struct denies unknown fields: a typo in a challenge (`check_typ:`)
//! must be an error the author sees, never a grader that silently does nothing.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The parsed frontmatter of a `CHALLENGE.md`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ChallengeSpec {
    /// Folder name; the global id is `<pack>/<id>`.
    pub id: String,
    pub title: String,
    /// Bump when tasks or graders change. Ratings and caches key on the content hash.
    #[serde(default = "one")]
    pub version: u32,
    /// 1 (warm-up) to 5 (hard).
    pub difficulty: u8,
    /// What the challenge exercises, e.g. `output-format`, `edge-cases`. Drives the coach.
    #[serde(default)]
    pub competencies: Vec<String>,
    /// Modes this challenge may appear in. Defaults to all of them.
    #[serde(default = "Mode::all")]
    pub modes: Vec<Mode>,
    #[serde(default)]
    pub runner: RunnerPref,
    #[serde(default)]
    pub budget: Budget,
    /// Path (relative to the challenge folder) of the SKILL.md players start from.
    #[serde(default)]
    pub starter: Option<String>,
    #[serde(default)]
    pub scoring: Weights,
    /// Optional: does the skill fire when it should, and only then?
    #[serde(default)]
    pub routing: Option<Routing>,
    pub tasks: Vec<TaskSpec>,
}

fn one() -> u32 {
    1
}

/// Where a challenge can be played.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Daily,
    Ladder,
    Live,
    Coach,
    Showdown,
}

impl Mode {
    pub fn all() -> Vec<Mode> {
        vec![
            Mode::Daily,
            Mode::Ladder,
            Mode::Live,
            Mode::Coach,
            Mode::Showdown,
        ]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Daily => "daily",
            Mode::Ladder => "ladder",
            Mode::Live => "live",
            Mode::Coach => "coach",
            Mode::Showdown => "showdown",
        }
    }
}

/// Which runner executes the skill.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RunnerPref {
    #[serde(default)]
    pub prefer: RunnerKind,
    /// Agent CLI for the agent runner. Only `claude-code` today.
    #[serde(default = "default_agent")]
    pub agent: String,
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    /// Tools the agent may use besides `Skill` (agent runner only).
    #[serde(default)]
    pub tools: Vec<String>,
}

impl Default for RunnerPref {
    fn default() -> Self {
        Self {
            prefer: RunnerKind::Any,
            agent: default_agent(),
            timeout_secs: default_timeout(),
            tools: vec![],
        }
    }
}

fn default_agent() -> String {
    "claude-code".into()
}
fn default_timeout() -> u64 {
    180
}

/// `llm` runs the skill as model context; `agent` runs a real agent CLI in a
/// sandbox; `any` lets the server pick whichever is configured.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RunnerKind {
    Llm,
    Agent,
    #[default]
    Any,
}

/// Token budgets. A skill over `skill_tokens` is rejected before anything runs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    #[serde(default = "default_skill_tokens")]
    pub skill_tokens: u32,
    #[serde(default = "default_run_tokens")]
    pub run_tokens: u32,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            skill_tokens: default_skill_tokens(),
            run_tokens: default_run_tokens(),
        }
    }
}

fn default_skill_tokens() -> u32 {
    2000
}
fn default_run_tokens() -> u32 {
    40_000
}

/// How the four score components are weighted.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Weights {
    #[serde(default = "w_correctness")]
    pub correctness: f64,
    #[serde(default = "w_routing")]
    pub routing: f64,
    #[serde(default = "w_efficiency")]
    pub efficiency: f64,
    #[serde(default = "w_quality")]
    pub quality: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            correctness: w_correctness(),
            routing: w_routing(),
            efficiency: w_efficiency(),
            quality: w_quality(),
        }
    }
}

fn w_correctness() -> f64 {
    0.6
}
fn w_routing() -> f64 {
    0.15
}
fn w_efficiency() -> f64 {
    0.15
}
fn w_quality() -> f64 {
    0.10
}

/// Routing checks: the skill competes with `distractors` for each prompt.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Routing {
    /// Paths of competing SKILL.md files (or folders containing one).
    #[serde(default)]
    pub distractors: Vec<String>,
    #[serde(default)]
    pub should_trigger: Vec<String>,
    #[serde(default)]
    pub should_not_trigger: Vec<String>,
}

/// One task the skill must handle.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TaskSpec {
    pub id: String,
    /// What the user asks the agent.
    pub prompt: String,
    /// Files (relative to the challenge folder) placed in the agent's workspace
    /// under their file name; inlined into the message for the LLM runner.
    #[serde(default)]
    pub files: Vec<String>,
    /// Hidden tasks show players only pass/fail counts, so skills can't be
    /// fitted to them.
    #[serde(default)]
    pub hidden: bool,
    #[serde(default = "one_f")]
    pub weight: f64,
    pub graders: Vec<GraderSpec>,
}

fn one_f() -> f64 {
    1.0
}

/// A grader as written in YAML. One flat struct (rather than a tagged enum)
/// so unknown keys are rejected; [`super::validate`] checks each type has the
/// fields it needs and [`crate::grader::Grader::from_spec`] makes it typed.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GraderSpec {
    #[serde(rename = "type")]
    pub kind: GraderType,
    /// A task passes only when every required grader passes. Default true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    /// Check this output file instead of the agent's final reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<String>,
    /// `regex`: every non-empty line must match, not just one place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_lines: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_sensitive: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<serde_json::Value>,
    /// `json_fields`: dotted path → expected value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<usize>,
    /// `command`: shell command run in the agent's workspace; exit 0 passes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// `command`: helper files copied in for the check (not visible to the agent).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rubric: Option<String>,
    /// `llm_judge`: score (0–1) needed to pass. Default 0.7.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass_at: Option<f64>,
}

/// Every grader type.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GraderType {
    #[default]
    Contains,
    NotContains,
    Regex,
    Equals,
    JsonValid,
    JsonSchema,
    JsonFields,
    MaxWords,
    FileExists,
    Command,
    LlmJudge,
}

impl GraderType {
    pub fn as_str(self) -> &'static str {
        match self {
            GraderType::Contains => "contains",
            GraderType::NotContains => "not_contains",
            GraderType::Regex => "regex",
            GraderType::Equals => "equals",
            GraderType::JsonValid => "json_valid",
            GraderType::JsonSchema => "json_schema",
            GraderType::JsonFields => "json_fields",
            GraderType::MaxWords => "max_words",
            GraderType::FileExists => "file_exists",
            GraderType::Command => "command",
            GraderType::LlmJudge => "llm_judge",
        }
    }
}
