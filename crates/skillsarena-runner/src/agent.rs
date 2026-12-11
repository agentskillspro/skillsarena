//! The agent CLI runner: a real Claude Code session with the skill installed.
//!
//! For each task: a throwaway project gets the task's files and the skill in
//! `.claude/skills/<name>/` (plus any routing distractors), Claude Code runs
//! the prompt non-interactively in the sandbox with only the challenge's tools
//! allowed, and afterwards the files it left behind are graded. `command`
//! graders run in the same sandbox, after the agent is done, with their helper
//! files copied in then (so the agent never sees them).

use crate::sandbox::{self, Sandbox};
use crate::{Runner, TaskContext, TaskRun};
use async_trait::async_trait;
use skillsarena_core::challenge::{GraderType, RunnerKind};
use skillsarena_core::grader::{Artifacts, GraderOutcome};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Overrides the `claude` binary for `none`/`bwrap` sandboxes (tests use a fake).
pub const BINARY_ENV: &str = "SKILLSARENA_CLAUDE_BIN";

/// Largest workspace file captured for grading.
const MAX_ARTIFACT_FILE: u64 = 1024 * 1024;
/// Most bytes captured across the workspace.
const MAX_ARTIFACT_TOTAL: u64 = 8 * 1024 * 1024;
/// How long a `command` grader may take.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(90);

/// Short-lived model credentials for one run, from the skillsarena gateway.
#[async_trait]
pub trait Gateway: Send + Sync {
    /// Open a lease good for `budget_tokens`. Returns its id and the env vars
    /// the agent needs (`ANTHROPIC_BASE_URL`, a one-run `ANTHROPIC_API_KEY`).
    async fn open(&self, budget_tokens: u64) -> Result<(String, Vec<(String, String)>), String>;
    /// Close the lease; returns the tokens used `(in, out)` as the gateway metered them.
    async fn close(&self, lease_id: &str) -> (u64, u64);
}

/// How the agent authenticates to the model.
#[derive(Clone)]
pub enum Credentials {
    /// Pass these env vars straight through (solo use on your own machine).
    Passthrough(Vec<(String, String)>),
    /// Per-run tokens from the gateway; real keys never enter the sandbox.
    Gateway(Arc<dyn Gateway>),
}

pub struct AgentCliRunner {
    pub sandbox: Sandbox,
    pub credentials: Credentials,
    /// `--model` for Claude Code (e.g. `claude-opus-5-5`); `None` = its default.
    pub model: Option<String>,
    /// Values scrubbed from anything stored.
    pub secrets: Vec<String>,
}

impl AgentCliRunner {
    fn binary(&self) -> String {
        match self.sandbox {
            Sandbox::Docker(_) => "claude".into(),
            _ => std::env::var(BINARY_ENV).unwrap_or_else(|_| "claude".into()),
        }
    }

    fn argv(&self, tools: &[String], prompt: &str) -> Vec<String> {
        let mut tools: Vec<String> = tools.to_vec();
        if !tools.iter().any(|t| t == "Skill") {
            tools.push("Skill".into());
        }
        let list = tools.join(",");
        let mut argv = vec![
            self.binary(),
            "-p".into(),
            "--output-format".into(),
            "stream-json".into(),
            "--verbose".into(),
            "--setting-sources".into(),
            "project".into(),
            "--tools".into(),
            list.clone(),
            "--allowedTools".into(),
            list,
            "--strict-mcp-config".into(),
            "--no-session-persistence".into(),
        ];
        if let Some(m) = &self.model {
            argv.push("--model".into());
            argv.push(m.clone());
        }
        argv.push("--".into());
        argv.push(prompt.into());
        argv
    }
}

fn write_skill(
    root: &Path,
    name: &str,
    skill_md: &str,
    files: &BTreeMap<String, Vec<u8>>,
) -> std::io::Result<()> {
    let dir = root.join(".claude/skills").join(name);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("SKILL.md"), skill_md)?;
    for (path, bytes) in files {
        let p = dir.join(path);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(p, bytes)?;
    }
    Ok(())
}

/// Everything the agent left in the workspace, except `.claude/`.
fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let path = e.path();
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if rel == ".claude" || rel.starts_with(".claude/") || rel.starts_with(".git/") {
                continue;
            }
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file() {
                let len = e.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
                if len > MAX_ARTIFACT_FILE || total + len > MAX_ARTIFACT_TOTAL {
                    continue;
                }
                if let Ok(bytes) = std::fs::read(&path) {
                    total += len;
                    out.insert(rel, bytes);
                }
            }
        }
    }
    out
}

/// What a Claude Code run said about the skill. Adapted from pruf-harness's
/// Claude Code adapter (MIT, github.com/agentskillspro/pruf), kept here so
/// skillsarena depends only on pruf-core.
#[derive(Debug, Default, Clone, PartialEq)]
struct StreamOutcome {
    /// Skills Claude invoked, in order.
    invoked: Vec<String>,
    /// The final reply.
    text: String,
    is_error: bool,
}

impl StreamOutcome {
    /// Did the agent invoke this skill? Plugin skills are namespaced
    /// (`plugin:skill`).
    fn fired(&self, name: &str) -> bool {
        self.invoked
            .iter()
            .any(|s| s == name || s.rsplit(':').next() == Some(name))
    }
}

/// Parse `claude -p --output-format stream-json --verbose` output.
fn parse_stream(stdout: &str) -> StreamOutcome {
    let mut out = StreamOutcome::default();
    for line in stdout.lines() {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        match event["type"].as_str() {
            Some("assistant") => {
                for block in event["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] == "tool_use"
                        && block["name"] == "Skill"
                        && let Some(s) = block["input"]["skill"].as_str()
                    {
                        out.invoked.push(s.to_string());
                    }
                }
            }
            Some("result") => {
                out.text = event["result"].as_str().unwrap_or_default().to_string();
                out.is_error = event["is_error"].as_bool().unwrap_or(false);
            }
            _ => {}
        }
    }
    out
}

/// `(input, output)` tokens from Claude Code's final `result` event.
fn usage(stdout: &str) -> (u64, u64) {
    for line in stdout.lines().rev() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if v["type"] == "result" {
            let u = &v["usage"];
            let input = [
                "input_tokens",
                "cache_read_input_tokens",
                "cache_creation_input_tokens",
            ]
            .iter()
            .map(|k| u[*k].as_u64().unwrap_or(0))
            .sum();
            return (input, u["output_tokens"].as_u64().unwrap_or(0));
        }
    }
    (0, 0)
}

fn last_lines(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join(" | ")
}

#[async_trait]
impl Runner for AgentCliRunner {
    fn kind(&self) -> RunnerKind {
        RunnerKind::Agent
    }

    fn profile(&self) -> String {
        format!(
            "agent:claude-code({})@{}",
            self.model.as_deref().unwrap_or("default"),
            self.sandbox.name()
        )
    }

    async fn run_task(&self, ctx: &TaskContext<'_>) -> TaskRun {
        let start = Instant::now();
        let fail = |e: String| TaskRun {
            error: Some(e),
            latency_ms: start.elapsed().as_millis() as u64,
            ..Default::default()
        };

        let tmp = match tempfile::Builder::new()
            .prefix("skillsarena-run-")
            .tempdir()
        {
            Ok(t) => t,
            Err(e) => return fail(format!("couldn't create a workspace: {e}")),
        };
        let ws = tmp.path().join("work");
        let setup = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(&ws)?;
            for f in &ctx.task.files {
                let name = f.rsplit('/').next().unwrap_or(f);
                if let Some(bytes) = ctx.challenge.files.get(f.trim_start_matches("./")) {
                    std::fs::write(ws.join(name), bytes)?;
                }
            }
            write_skill(&ws, &ctx.skill.name, &ctx.skill.skill_md, &ctx.skill.files)?;
            for (path, text) in ctx.challenge.distractor_skills() {
                let name = pruf_core::parse_skill(&text)
                    .map(|s| s.name)
                    .unwrap_or_else(|_| path.replace('/', "-"));
                if name != ctx.skill.name {
                    write_skill(&ws, &name, &text, &BTreeMap::new())?;
                }
            }
            // No hooks, no MCP servers, nothing from the host's settings.
            std::fs::write(ws.join(".claude/settings.json"), "{}\n")?;
            Ok(())
        })();
        if let Err(e) = setup {
            return fail(format!("couldn't set up the workspace: {e}"));
        }

        let (lease, mut env) = match &self.credentials {
            Credentials::Passthrough(env) => (None, env.clone()),
            Credentials::Gateway(g) => {
                match g.open(ctx.challenge.spec.budget.run_tokens as u64).await {
                    Ok((id, env)) => (Some((g.clone(), id)), env),
                    Err(e) => return fail(format!("model gateway: {e}")),
                }
            }
        };
        for (k, v) in [
            ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
            ("DISABLE_TELEMETRY", "1"),
            ("DISABLE_AUTOUPDATER", "1"),
            ("DISABLE_ERROR_REPORTING", "1"),
        ] {
            env.push((k.into(), v.into()));
        }

        let name = format!(
            "skillsarena-{}",
            tmp.path()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("run")
                .trim_start_matches('.')
        );
        let argv = self.argv(&ctx.challenge.spec.runner.tools, &ctx.task.prompt);
        let cmd = self.sandbox.command(&ws, &argv, &env, &name);
        let timeout = Duration::from_secs(ctx.challenge.spec.runner.timeout_secs);
        let out = sandbox::run(&self.sandbox, cmd, &name, timeout).await;
        let metered = match &lease {
            Some((g, id)) => Some(g.close(id).await),
            None => None,
        };
        let out = match out {
            Ok(o) => o,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return fail(format!(
                    "the agent runner couldn't start `{}`: is it installed?",
                    argv[0]
                ));
            }
            Err(e) => return fail(format!("the agent didn't start: {e}")),
        };
        if out.timed_out {
            return fail(format!(
                "the agent didn't finish within {}s",
                timeout.as_secs()
            ));
        }
        let outcome = parse_stream(&out.stdout);
        let (mut tin, mut tout) = usage(&out.stdout);
        if let Some((min, mout)) = metered {
            tin = tin.max(min);
            tout = tout.max(mout);
        }
        if outcome.is_error || (out.status != Some(0) && outcome.text.is_empty()) {
            let detail = if outcome.text.is_empty() {
                last_lines(&out.stderr, 3)
            } else {
                outcome.text.clone()
            };
            return TaskRun {
                error: Some(crate::redact(
                    &format!("the agent failed: {detail}"),
                    &self.secrets,
                )),
                tokens_in: tin,
                tokens_out: tout,
                latency_ms: start.elapsed().as_millis() as u64,
                ..Default::default()
            };
        }

        let files = snapshot(&ws);
        let mut runner_graded = BTreeMap::new();
        for (i, g) in ctx.task.graders.iter().enumerate() {
            if g.kind != GraderType::Command {
                continue;
            }
            let required = g.required.unwrap_or(true);
            let mut copied = true;
            for f in &g.files {
                let fname = f.rsplit('/').next().unwrap_or(f);
                match ctx.challenge.files.get(f.trim_start_matches("./")) {
                    Some(bytes) => copied &= std::fs::write(ws.join(fname), bytes).is_ok(),
                    None => copied = false,
                }
            }
            if !copied {
                runner_graded.insert(
                    i,
                    GraderOutcome::error("command", required, "couldn't copy the check's files"),
                );
                continue;
            }
            let run = g.run.clone().unwrap_or_default();
            let gname = format!("{name}-check{i}");
            let cmd =
                self.sandbox
                    .command(&ws, &["sh".into(), "-c".into(), run.clone()], &[], &gname);
            let o = match sandbox::run(&self.sandbox, cmd, &gname, COMMAND_TIMEOUT).await {
                Ok(o) if o.timed_out => {
                    GraderOutcome::fail("command", required, format!("`{run}` timed out"))
                }
                Ok(o) if o.status == Some(0) => GraderOutcome::pass(
                    "command",
                    required,
                    crate::excerpt(&last_lines(&o.stdout, 2), 200),
                ),
                Ok(o) => {
                    let why = last_lines(&format!("{}\n{}", o.stdout, o.stderr), 3);
                    GraderOutcome::fail("command", required, crate::excerpt(&why, 300))
                }
                Err(e) => GraderOutcome::error(
                    "command",
                    required,
                    format!("couldn't run the check: {e}"),
                ),
            };
            runner_graded.insert(i, o);
        }

        TaskRun {
            artifacts: Artifacts {
                final_text: crate::redact(&outcome.text, &self.secrets),
                files,
            },
            tokens_in: tin,
            tokens_out: tout,
            latency_ms: start.elapsed().as_millis() as u64,
            error: None,
            refused: false,
            skill_fired: Some(outcome.fired(&ctx.skill.name)),
            runner_graded,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argv_never_skips_permissions() {
        let r = AgentCliRunner {
            sandbox: Sandbox::None,
            credentials: Credentials::Passthrough(vec![]),
            model: Some("claude-opus-5-5".into()),
            secrets: vec![],
        };
        let argv = r.argv(&["Read".into(), "Write".into()], "do it");
        let joined = argv.join(" ");
        assert!(!joined.contains("dangerously"));
        assert!(joined.contains("--allowedTools Read,Write,Skill"));
        assert!(joined.contains("--setting-sources project"));
        assert!(joined.ends_with("--model claude-opus-5-5 -- do it"));
    }

    #[test]
    fn parses_the_stream() {
        let s = concat!(
            "{\"type\":\"system\",\"subtype\":\"init\",\"skills\":[\"greeting\"]}\n",
            "not json\n",
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Skill\",\"input\":{\"skill\":\"plugin:greeting\"}}]}}\n",
            "{\"type\":\"result\",\"is_error\":false,\"result\":\"done\"}\n",
        );
        let o = parse_stream(s);
        assert!(o.fired("greeting"));
        assert!(!o.fired("other"));
        assert_eq!(o.text, "done");
        assert!(!o.is_error);
    }

    #[test]
    fn reads_usage_from_the_result_event() {
        let s = "{\"type\":\"system\"}\n{\"type\":\"result\",\"usage\":{\"input_tokens\":100,\"cache_read_input_tokens\":50,\"output_tokens\":20}}\n";
        assert_eq!(usage(s), (150, 20));
    }
}
