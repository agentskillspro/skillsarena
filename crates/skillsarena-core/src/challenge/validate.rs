//! Static checks for a challenge: everything that can be wrong without
//! running anything. `skillsarena challenge validate` also runs the starter
//! skill through the fake runner (in skillsarena-runner) to catch graders
//! that pass no matter what.

use super::{Challenge, GraderSpec, GraderType, MAX_CHALLENGE_FILE_BYTES, RunnerKind};
use serde::Serialize;
use std::collections::HashSet;

/// One problem found in a challenge.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Problem {
    /// Where: `tasks[iso].graders[1]`, `routing.distractors[0]`, …
    pub at: String,
    pub message: String,
}

/// Every problem found. A challenge with any `errors` is not served.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ValidationReport {
    pub id: String,
    pub errors: Vec<Problem>,
    pub warnings: Vec<Problem>,
}

impl ValidationReport {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
    fn err(&mut self, at: impl Into<String>, message: impl Into<String>) {
        self.errors.push(Problem {
            at: at.into(),
            message: message.into(),
        });
    }
    fn warn(&mut self, at: impl Into<String>, message: impl Into<String>) {
        self.warnings.push(Problem {
            at: at.into(),
            message: message.into(),
        });
    }
}

/// Check a loaded challenge.
pub fn validate(c: &Challenge) -> ValidationReport {
    let spec = &c.spec;
    let mut r = ValidationReport {
        id: c.global_id(),
        ..Default::default()
    };

    if crate::name::validate_skill_name(&spec.id).is_err() {
        r.err(
            "id",
            "ids may only contain lowercase letters, digits and single hyphens",
        );
    }
    if spec.title.trim().is_empty() {
        r.err("title", "a title is required");
    }
    if !(1..=5).contains(&spec.difficulty) {
        r.err("difficulty", "difficulty must be 1–5");
    }
    if spec.modes.is_empty() {
        r.err(
            "modes",
            "list at least one mode, or leave `modes` out for all of them",
        );
    }
    if spec.budget.skill_tokens == 0 || spec.budget.run_tokens == 0 {
        r.err("budget", "budgets must be above zero");
    }
    if spec.runner.timeout_secs == 0 || spec.runner.timeout_secs > 1800 {
        r.err("runner.timeout_secs", "timeout must be 1–1800 seconds");
    }
    if spec.runner.agent != "claude-code" {
        r.err(
            "runner.agent",
            format!(
                "unknown agent `{}`; supported: claude-code",
                spec.runner.agent
            ),
        );
    }
    let w = &spec.scoring;
    for (name, v) in [
        ("correctness", w.correctness),
        ("routing", w.routing),
        ("efficiency", w.efficiency),
        ("quality", w.quality),
    ] {
        if !(0.0..=1.0).contains(&v) {
            r.err(format!("scoring.{name}"), "weights must be between 0 and 1");
        }
    }
    if w.correctness <= 0.0 {
        r.err("scoring.correctness", "correctness must carry some weight");
    }
    if c.brief.trim().is_empty() {
        r.warn(
            "brief",
            "the CHALLENGE.md body is empty; players see it as the brief",
        );
    }
    if spec.competencies.is_empty() {
        r.warn(
            "competencies",
            "no competencies: the coach can't place this challenge",
        );
    }

    if let Some(starter) = &spec.starter {
        match c.starter_skill() {
            None => r.err(
                "starter",
                format!("`{starter}` isn't a SKILL.md in the challenge folder"),
            ),
            Some(text) => {
                let check = crate::skill::check(&text, &Default::default());
                if !check.valid {
                    let why = check
                        .errors
                        .first()
                        .map(|e| e.message.clone())
                        .unwrap_or_default();
                    r.err("starter", format!("the starter skill wouldn't load: {why}"));
                }
                if check.skill_tokens > spec.budget.skill_tokens {
                    r.err(
                        "starter",
                        format!(
                            "the starter is {} tokens, over the {}-token budget",
                            check.skill_tokens, spec.budget.skill_tokens
                        ),
                    );
                }
            }
        }
    }

    if let Some(routing) = &spec.routing {
        if routing.should_trigger.is_empty() && routing.should_not_trigger.is_empty() {
            r.err(
                "routing",
                "routing needs should_trigger and/or should_not_trigger prompts",
            );
        }
        for (i, prompt) in routing.should_trigger.iter().enumerate() {
            if prompt.trim().is_empty() {
                r.err(
                    format!("routing.should_trigger[{i}]"),
                    "the prompt is empty",
                );
            }
            if routing.should_not_trigger.iter().any(|p| p == prompt) {
                r.err(
                    format!("routing.should_trigger[{i}]"),
                    "a prompt can't be in both should_trigger and should_not_trigger",
                );
            }
        }
        for (i, prompt) in routing.should_not_trigger.iter().enumerate() {
            if prompt.trim().is_empty() {
                r.err(
                    format!("routing.should_not_trigger[{i}]"),
                    "the prompt is empty",
                );
            }
        }
        let found = c.distractor_skills();
        for (i, d) in routing.distractors.iter().enumerate() {
            if !found.iter().any(|(p, _)| p == d) {
                r.err(
                    format!("routing.distractors[{i}]"),
                    format!("`{d}` isn't a SKILL.md (or a folder with one) in the challenge"),
                );
            }
        }
        if !routing.should_not_trigger.is_empty() && routing.distractors.is_empty() {
            r.warn(
                "routing",
                "should_not_trigger prompts work best with distractor skills to route to instead",
            );
        }
    }

    if spec.tasks.is_empty() {
        r.err("tasks", "a challenge needs at least one task");
    }
    let mut seen = HashSet::new();
    let agent_only = spec.runner.prefer == RunnerKind::Agent;
    let mut visible = 0;
    for task in &spec.tasks {
        let at = format!("tasks[{}]", task.id);
        if !seen.insert(task.id.as_str()) {
            r.err(&at, "task ids must be unique");
        }
        if task.prompt.trim().is_empty() {
            r.err(&at, "the prompt is empty");
        }
        if task.weight.is_nan() || task.weight <= 0.0 {
            r.err(&at, "weight must be above zero");
        }
        if !task.hidden {
            visible += 1;
        }
        for f in &task.files {
            check_file(c, &mut r, &format!("{at}.files"), f);
        }
        if task.graders.is_empty() {
            r.err(&at, "a task needs at least one grader");
        }
        if !task.graders.iter().any(|g| g.required.unwrap_or(true)) {
            r.err(
                &at,
                "at least one grader must be required, or the task passes no matter what",
            );
        }
        if task
            .graders
            .iter()
            .all(|g| g.kind == GraderType::NotContains)
        {
            r.warn(&at, "only not_contains graders: an empty reply passes");
        }
        for (i, g) in task.graders.iter().enumerate() {
            check_grader(
                c,
                &mut r,
                &format!("{at}.graders[{i}]"),
                g,
                agent_only || spec.runner.prefer == RunnerKind::Any,
            );
        }
    }
    if visible == 0 && !spec.tasks.is_empty() {
        r.warn(
            "tasks",
            "every task is hidden; players get no feedback to improve from",
        );
    }
    r
}

fn check_file(c: &Challenge, r: &mut ValidationReport, at: &str, path: &str) {
    let key = path.trim_start_matches("./");
    match c.files.get(key) {
        None => r.err(
            at,
            format!(
                "`{path}` isn't in the challenge folder (or is over {} KB)",
                MAX_CHALLENGE_FILE_BYTES / 1024
            ),
        ),
        Some(_) if key.contains("..") => r.err(at, "paths must stay inside the challenge folder"),
        Some(_) => {}
    }
}

fn need<T>(r: &mut ValidationReport, at: &str, v: &Option<T>, field: &str, kind: GraderType) {
    if v.is_none() {
        r.err(at, format!("{} needs `{field}`", kind.as_str()));
    }
}

fn check_grader(c: &Challenge, r: &mut ValidationReport, at: &str, g: &GraderSpec, agent_ok: bool) {
    use GraderType::*;
    let k = g.kind;
    match k {
        Contains | NotContains | Equals => need(r, at, &g.value, "value", k),
        Regex => {
            need(r, at, &g.regex, "regex", k);
            if let Some(re) = &g.regex
                && let Err(e) = regex::Regex::new(re)
            {
                r.err(at, format!("the regex doesn't compile: {e}"));
            }
        }
        JsonSchema => {
            need(r, at, &g.schema, "schema", k);
            if let Some(s) = &g.schema
                && let Err(e) = jsonschema::validator_for(s)
            {
                r.err(at, format!("the schema is invalid: {e}"));
            }
        }
        JsonFields => {
            need(r, at, &g.fields, "fields", k);
            if g.fields.as_ref().is_some_and(|f| f.is_empty()) {
                r.err(at, "json_fields needs at least one field");
            }
        }
        MaxWords => need(r, at, &g.max, "max", k),
        FileExists => need(r, at, &g.path, "path", k),
        JsonValid => {}
        Command => {
            need(r, at, &g.run, "run", k);
            if !agent_ok {
                r.err(
                    at,
                    "command graders need the agent runner; set runner.prefer to agent",
                );
            }
            for f in &g.files {
                check_file(c, r, &format!("{at}.files"), f);
            }
        }
        LlmJudge => {
            need(r, at, &g.rubric, "rubric", k);
            if let Some(p) = g.pass_at
                && !(0.0..=1.0).contains(&p)
            {
                r.err(at, "pass_at must be between 0 and 1");
            }
        }
    }
    // Fields that mean nothing for this type are almost always a mistake.
    let stray: Vec<&str> = [
        (
            "value",
            g.value.is_some() && !matches!(k, Contains | NotContains | Equals),
        ),
        ("regex", g.regex.is_some() && k != Regex),
        ("all_lines", g.all_lines.is_some() && k != Regex),
        ("schema", g.schema.is_some() && k != JsonSchema),
        ("fields", g.fields.is_some() && k != JsonFields),
        ("max", g.max.is_some() && k != MaxWords),
        ("run", g.run.is_some() && k != Command),
        ("files", !g.files.is_empty() && k != Command),
        ("rubric", g.rubric.is_some() && k != LlmJudge),
        ("pass_at", g.pass_at.is_some() && k != LlmJudge),
        ("path", g.path.is_some() && matches!(k, Command | LlmJudge)),
    ]
    .into_iter()
    .filter_map(|(n, bad)| bad.then_some(n))
    .collect();
    if !stray.is_empty() {
        r.err(
            at,
            format!("{} doesn't use {}", k.as_str(), stray.join(", ")),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::load_pack_files;
    use super::*;

    fn load(md: &str, extra: &[(&str, &str)]) -> Challenge {
        let mut files = vec![("c/CHALLENGE.md".to_string(), md.as_bytes().to_vec())];
        files.extend(
            extra
                .iter()
                .map(|(k, v)| (format!("c/{k}"), v.as_bytes().to_vec())),
        );
        let p = load_pack_files("t", files);
        assert!(p.errors.is_empty(), "{:?}", p.errors);
        p.challenges.into_iter().next().unwrap()
    }

    const OK: &str = "---\nid: c\ntitle: C\ndifficulty: 2\ncompetencies: [format]\nstarter: starter\ntasks:\n  - id: a\n    prompt: do it\n    files: [fixtures/in.txt]\n    graders:\n      - type: regex\n        regex: '^ok$'\n---\nBrief.\n";
    const STARTER: &str = "---\nname: c-starter\ndescription: Formats replies for the c challenge. Use when the user asks to format, clean or tidy text output.\n---\n\nReply with ok.\n";

    #[test]
    fn a_good_challenge_passes() {
        let c = load(
            OK,
            &[("starter/SKILL.md", STARTER), ("fixtures/in.txt", "x")],
        );
        let r = validate(&c);
        assert!(r.ok(), "{:?}", r.errors);
    }

    #[test]
    fn catches_missing_files_bad_regex_and_stray_fields() {
        let md = OK.replace("'^ok$'", "'(unclosed'\n        value: stray");
        let c = load(&md, &[]);
        let r = validate(&c);
        let msgs: Vec<_> = r.errors.iter().map(|p| p.message.as_str()).collect();
        assert!(
            msgs.iter().any(|m| m.contains("fixtures/in.txt")),
            "{msgs:?}"
        );
        assert!(
            msgs.iter().any(|m| m.contains("doesn't compile")),
            "{msgs:?}"
        );
        assert!(
            msgs.iter().any(|m| m.contains("doesn't use value")),
            "{msgs:?}"
        );
        assert!(msgs.iter().any(|m| m.contains("starter")), "{msgs:?}");
    }

    #[test]
    fn grader_missing_its_config_is_an_error() {
        let md = OK.replace(
            "      - type: regex\n        regex: '^ok$'",
            "      - type: json_fields",
        );
        let r = validate(&load(
            &md,
            &[("starter/SKILL.md", STARTER), ("fixtures/in.txt", "x")],
        ));
        assert!(
            r.errors
                .iter()
                .any(|p| p.message.contains("needs `fields`")),
            "{:?}",
            r.errors
        );
    }

    #[test]
    fn command_graders_need_the_agent_runner() {
        let md = OK
            .replace("difficulty: 2", "difficulty: 2\nrunner:\n  prefer: llm")
            .replace(
                "      - type: regex\n        regex: '^ok$'",
                "      - type: command\n        run: ./check.sh",
            );
        let r = validate(&load(
            &md,
            &[("starter/SKILL.md", STARTER), ("fixtures/in.txt", "x")],
        ));
        assert!(
            r.errors.iter().any(|p| p.message.contains("agent runner")),
            "{:?}",
            r.errors
        );
    }

    #[test]
    fn routing_rejects_empty_and_duplicate_prompts() {
        let md = OK.replace(
            "tasks:",
            "routing:\n  should_trigger:\n    - draft a reply\n    - '   '\n  should_not_trigger:\n    - draft a reply\n\ntasks:",
        );
        let r = validate(&load(
            &md,
            &[("starter/SKILL.md", STARTER), ("fixtures/in.txt", "x")],
        ));
        assert!(
            r.errors
                .iter()
                .any(|p| p.at == "routing.should_trigger[1]" && p.message == "the prompt is empty"),
            "{:?}",
            r.errors
        );
        assert!(
            r.errors.iter().any(|p| p
                .message
                .contains("can't be in both should_trigger and should_not_trigger")),
            "{:?}",
            r.errors
        );
    }

    #[test]
    fn optional_only_graders_are_rejected() {
        let md = OK.replace("regex: '^ok$'", "regex: '^ok$'\n        required: false");
        let r = validate(&load(
            &md,
            &[("starter/SKILL.md", STARTER), ("fixtures/in.txt", "x")],
        ));
        assert!(
            r.errors
                .iter()
                .any(|p| p.message.contains("passes no matter what"))
        );
    }
}
