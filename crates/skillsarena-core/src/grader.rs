//! Graders: does what the agent produced meet the task?
//!
//! Deterministic graders run here. `command` (needs the agent's sandbox) and
//! `llm_judge` (needs a model) are *deferred*: [`evaluate`] returns `None` and
//! the runner fills them in.
//!
//! Every failure to grade is an `Error`, never a `Pass`. A run with any error
//! is void (see [`crate::scoring`]); nothing is ever marked correct because a
//! check couldn't run.

use crate::challenge::{GraderSpec, GraderType};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a run produced: the agent's final reply and the files in its workspace.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Artifacts {
    pub final_text: String,
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Artifacts {
    /// Parse files out of a model reply. The LLM runner asks for each output
    /// file as a fenced block whose info string is `file:<path>`:
    ///
    /// ````text
    /// ```file:out.csv
    /// date
    /// 2024-01-02
    /// ```
    /// ````
    pub fn from_reply(reply: &str) -> Self {
        let mut files = BTreeMap::new();
        let mut lines = reply.lines().peekable();
        while let Some(line) = lines.next() {
            let t = line.trim_start();
            let fence_len = t.chars().take_while(|c| *c == '`').count();
            if fence_len < 3 {
                continue;
            }
            let info = t[fence_len..].trim();
            let Some(path) = info.strip_prefix("file:").map(str::trim) else {
                continue;
            };
            let fence = "`".repeat(fence_len);
            let mut body = Vec::new();
            for l in lines.by_ref() {
                if l.trim() == fence {
                    break;
                }
                body.push(l);
            }
            if !path.is_empty() && !path.contains("..") && !path.starts_with('/') {
                let mut text = body.join("\n");
                text.push('\n');
                files.insert(path.to_string(), text.into_bytes());
            }
        }
        Self {
            final_text: reply.to_string(),
            files,
        }
    }
}

/// The result of one grader.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GraderOutcome {
    #[serde(rename = "type")]
    pub kind: String,
    pub status: GraderStatus,
    /// 0–1. Binary graders give 0 or 1; `llm_judge` gives the judge's score.
    pub score: f64,
    pub required: bool,
    /// Short human-readable explanation, shown to players (except on hidden tasks).
    pub detail: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GraderStatus {
    Pass,
    Fail,
    /// The grader couldn't run. Never counts as a pass.
    Error,
}

impl GraderOutcome {
    pub fn pass(kind: &str, required: bool, detail: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            status: GraderStatus::Pass,
            score: 1.0,
            required,
            detail: detail.into(),
        }
    }
    pub fn fail(kind: &str, required: bool, detail: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            status: GraderStatus::Fail,
            score: 0.0,
            required,
            detail: detail.into(),
        }
    }
    pub fn error(kind: &str, required: bool, detail: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            status: GraderStatus::Error,
            score: 0.0,
            required,
            detail: detail.into(),
        }
    }
    /// A judged score against a threshold.
    pub fn scored(
        kind: &str,
        required: bool,
        score: f64,
        pass_at: f64,
        detail: impl Into<String>,
    ) -> Self {
        let score = if score.is_finite() {
            score.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let status = if score >= pass_at {
            GraderStatus::Pass
        } else {
            GraderStatus::Fail
        };
        Self {
            kind: kind.into(),
            status,
            score,
            required,
            detail: detail.into(),
        }
    }
}

/// Run a deterministic grader. Returns `None` for deferred graders
/// (`command`, `llm_judge`), which the runner evaluates.
pub fn evaluate(spec: &GraderSpec, artifacts: &Artifacts) -> Option<GraderOutcome> {
    let kind = spec.kind.as_str();
    let required = spec.required.unwrap_or(true);
    if matches!(spec.kind, GraderType::Command | GraderType::LlmJudge) {
        return None;
    }

    if spec.kind == GraderType::FileExists {
        let Some(path) = &spec.path else {
            return Some(GraderOutcome::error(
                kind,
                required,
                "file_exists needs a path",
            ));
        };
        return Some(if artifacts.files.contains_key(path) {
            GraderOutcome::pass(kind, required, format!("{path} exists"))
        } else {
            GraderOutcome::fail(kind, required, format!("{path} wasn't produced"))
        });
    }

    // Every other grader reads a target: a file if `path` is set, else the reply.
    let (target, what) = match &spec.path {
        Some(p) => match artifacts.files.get(p) {
            Some(bytes) => match String::from_utf8(bytes.clone()) {
                Ok(s) => (s, p.clone()),
                Err(_) => {
                    return Some(GraderOutcome::fail(
                        kind,
                        required,
                        format!("{p} isn't UTF-8 text"),
                    ));
                }
            },
            None => {
                return Some(GraderOutcome::fail(
                    kind,
                    required,
                    format!("{p} wasn't produced"),
                ));
            }
        },
        None => (artifacts.final_text.clone(), "the reply".to_string()),
    };
    let case_sensitive = spec.case_sensitive.unwrap_or(false);
    let fold = |s: &str| {
        if case_sensitive {
            s.to_string()
        } else {
            s.to_lowercase()
        }
    };

    let outcome = match spec.kind {
        GraderType::Contains | GraderType::NotContains => {
            let Some(value) = &spec.value else {
                return Some(GraderOutcome::error(
                    kind,
                    required,
                    format!("{kind} needs a value"),
                ));
            };
            let found = fold(&target).contains(&fold(value));
            let want = spec.kind == GraderType::Contains;
            match (found, want) {
                (true, true) => {
                    GraderOutcome::pass(kind, required, format!("{what} contains “{value}”"))
                }
                (false, true) => {
                    GraderOutcome::fail(kind, required, format!("{what} doesn't contain “{value}”"))
                }
                (false, false) => {
                    GraderOutcome::pass(kind, required, format!("{what} doesn't contain “{value}”"))
                }
                (true, false) => GraderOutcome::fail(
                    kind,
                    required,
                    format!("{what} contains “{value}”, which it shouldn't"),
                ),
            }
        }
        GraderType::Equals => {
            let Some(value) = &spec.value else {
                return Some(GraderOutcome::error(kind, required, "equals needs a value"));
            };
            if fold(target.trim()) == fold(value.trim()) {
                GraderOutcome::pass(kind, required, format!("{what} matches exactly"))
            } else {
                GraderOutcome::fail(
                    kind,
                    required,
                    format!("{what} isn't exactly “{}”", value.trim()),
                )
            }
        }
        GraderType::Regex => {
            let Some(pattern) = &spec.regex else {
                return Some(GraderOutcome::error(kind, required, "regex needs a regex"));
            };
            let pattern = if case_sensitive {
                pattern.clone()
            } else {
                format!("(?i){pattern}")
            };
            let re = match Regex::new(&pattern) {
                Ok(re) => re,
                Err(e) => {
                    return Some(GraderOutcome::error(
                        kind,
                        required,
                        format!("bad regex: {e}"),
                    ));
                }
            };
            if spec.all_lines.unwrap_or(false) {
                let bad: Vec<_> = target
                    .lines()
                    .filter(|l| !l.trim().is_empty() && !re.is_match(l))
                    .collect();
                if bad.is_empty() && target.lines().any(|l| !l.trim().is_empty()) {
                    GraderOutcome::pass(kind, required, format!("every line of {what} matches"))
                } else if bad.is_empty() {
                    GraderOutcome::fail(kind, required, format!("{what} is empty"))
                } else {
                    GraderOutcome::fail(
                        kind,
                        required,
                        format!(
                            "{} line(s) of {what} don't match, e.g. “{}”",
                            bad.len(),
                            truncate(bad[0], 80)
                        ),
                    )
                }
            } else if re.is_match(&target) {
                GraderOutcome::pass(
                    kind,
                    required,
                    format!("{what} matches /{}/", spec.regex.as_deref().unwrap_or("")),
                )
            } else {
                GraderOutcome::fail(
                    kind,
                    required,
                    format!(
                        "{what} doesn't match /{}/",
                        spec.regex.as_deref().unwrap_or("")
                    ),
                )
            }
        }
        GraderType::MaxWords => {
            let Some(max) = spec.max else {
                return Some(GraderOutcome::error(kind, required, "max_words needs max"));
            };
            let n = target.split_whitespace().count();
            if n <= max {
                GraderOutcome::pass(kind, required, format!("{n} words (max {max})"))
            } else {
                GraderOutcome::fail(kind, required, format!("{n} words; the limit is {max}"))
            }
        }
        GraderType::JsonValid => match extract_json(&target) {
            Ok(_) => GraderOutcome::pass(kind, required, format!("{what} is valid JSON")),
            Err(e) => GraderOutcome::fail(kind, required, format!("{what} isn't valid JSON: {e}")),
        },
        GraderType::JsonSchema => {
            let Some(schema) = &spec.schema else {
                return Some(GraderOutcome::error(
                    kind,
                    required,
                    "json_schema needs a schema",
                ));
            };
            let validator = match jsonschema::validator_for(schema) {
                Ok(v) => v,
                Err(e) => {
                    return Some(GraderOutcome::error(
                        kind,
                        required,
                        format!("bad schema: {e}"),
                    ));
                }
            };
            match extract_json(&target) {
                Err(e) => {
                    GraderOutcome::fail(kind, required, format!("{what} isn't valid JSON: {e}"))
                }
                Ok(doc) => {
                    let errors: Vec<String> = validator
                        .iter_errors(&doc)
                        .map(|e| format!("{} {}", e.instance_path(), e))
                        .take(3)
                        .collect();
                    if errors.is_empty() {
                        GraderOutcome::pass(kind, required, format!("{what} matches the schema"))
                    } else {
                        GraderOutcome::fail(
                            kind,
                            required,
                            format!("schema: {}", errors.join("; ")),
                        )
                    }
                }
            }
        }
        GraderType::JsonFields => {
            let Some(fields) = &spec.fields else {
                return Some(GraderOutcome::error(
                    kind,
                    required,
                    "json_fields needs fields",
                ));
            };
            match extract_json(&target) {
                Err(e) => {
                    GraderOutcome::fail(kind, required, format!("{what} isn't valid JSON: {e}"))
                }
                Ok(doc) => {
                    let mut wrong = Vec::new();
                    for (path, expected) in fields {
                        let got = lookup(&doc, path);
                        if !json_matches(got, expected, case_sensitive) {
                            wrong.push(format!(
                                "{path} = {} (want {expected})",
                                got.map(|v| v.to_string())
                                    .unwrap_or_else(|| "missing".into())
                            ));
                        }
                    }
                    let n = fields.len();
                    let score = if n == 0 {
                        1.0
                    } else {
                        (n - wrong.len()) as f64 / n as f64
                    };
                    let mut o = if wrong.is_empty() {
                        GraderOutcome::pass(kind, required, format!("all {n} field(s) match"))
                    } else {
                        GraderOutcome::fail(kind, required, truncate(&wrong.join("; "), 300))
                    };
                    o.score = score;
                    o
                }
            }
        }
        GraderType::FileExists | GraderType::Command | GraderType::LlmJudge => {
            unreachable!("handled above")
        }
    };
    Some(outcome)
}

/// Read JSON from a reply: a fenced ```json block if there is one, else the
/// whole text.
pub fn extract_json(text: &str) -> Result<serde_json::Value, String> {
    let trimmed = text.trim();
    if let Ok(v) = serde_json::from_str(trimmed) {
        return Ok(v);
    }
    let mut in_block = false;
    let mut block = Vec::new();
    for line in trimmed.lines() {
        let t = line.trim();
        if !in_block && (t == "```json" || t == "```JSON" || t == "```") {
            in_block = true;
            block.clear();
            continue;
        }
        if in_block && t == "```" {
            if let Ok(v) = serde_json::from_str(&block.join("\n")) {
                return Ok(v);
            }
            in_block = false;
            continue;
        }
        if in_block {
            block.push(line);
        }
    }
    serde_json::from_str::<serde_json::Value>(trimmed).map_err(|e| e.to_string())
}

/// `a.b.0.c` lookup.
fn lookup<'a>(doc: &'a serde_json::Value, path: &str) -> Option<&'a serde_json::Value> {
    let mut cur = doc;
    for part in path.split('.') {
        cur = match cur {
            serde_json::Value::Object(m) => m.get(part)?,
            serde_json::Value::Array(a) => a.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn json_matches(
    got: Option<&serde_json::Value>,
    want: &serde_json::Value,
    case_sensitive: bool,
) -> bool {
    use serde_json::Value;
    let Some(got) = got else { return false };
    match (got, want) {
        (Value::String(a), Value::String(b)) => {
            if case_sensitive {
                a.trim() == b.trim()
            } else {
                a.trim().to_lowercase() == b.trim().to_lowercase()
            }
        }
        (Value::Number(a), Value::Number(b)) => match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() < 1e-9,
            _ => a == b,
        },
        // "42" vs 42: models often quote numbers; accept the same value.
        (Value::String(a), Value::Number(b)) | (Value::Number(b), Value::String(a)) => a
            .trim()
            .parse::<f64>()
            .ok()
            .zip(b.as_f64())
            .is_some_and(|(x, y)| (x - y).abs() < 1e-9),
        _ => got == want,
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn g(kind: GraderType) -> GraderSpec {
        GraderSpec {
            kind,
            ..Default::default()
        }
    }

    fn reply(s: &str) -> Artifacts {
        Artifacts::from_reply(s)
    }

    #[test]
    fn contains_is_case_insensitive_by_default() {
        let spec = GraderSpec {
            value: Some("Paris".into()),
            ..g(GraderType::Contains)
        };
        assert_eq!(
            evaluate(&spec, &reply("it's paris")).unwrap().status,
            GraderStatus::Pass
        );
        let spec = GraderSpec {
            case_sensitive: Some(true),
            ..spec
        };
        assert_eq!(
            evaluate(&spec, &reply("it's paris")).unwrap().status,
            GraderStatus::Fail
        );
    }

    #[test]
    fn missing_value_is_an_error_never_a_pass() {
        // The old prompt arena treated a misparsed check as "always correct".
        // A grader with its config missing must error, and errors never pass.
        for kind in [
            GraderType::Contains,
            GraderType::Equals,
            GraderType::Regex,
            GraderType::MaxWords,
            GraderType::JsonSchema,
            GraderType::JsonFields,
        ] {
            let o = evaluate(&g(kind), &reply("")).unwrap();
            assert_eq!(o.status, GraderStatus::Error, "{kind:?}");
            assert_eq!(o.score, 0.0);
        }
    }

    #[test]
    fn regex_all_lines() {
        let spec = GraderSpec {
            regex: Some(r"^\d{4}-\d{2}-\d{2}".into()),
            all_lines: Some(true),
            path: Some("out.csv".into()),
            ..g(GraderType::Regex)
        };
        let ok = reply("done\n```file:out.csv\n2024-01-02,a\n2024-02-03,b\n```\n");
        assert_eq!(evaluate(&spec, &ok).unwrap().status, GraderStatus::Pass);
        let bad = reply("```file:out.csv\n2024-01-02,a\n02/03/2024,b\n```");
        let o = evaluate(&spec, &bad).unwrap();
        assert_eq!(o.status, GraderStatus::Fail);
        assert!(o.detail.contains("02/03/2024"));
        let none = reply("no file");
        assert!(
            evaluate(&spec, &none)
                .unwrap()
                .detail
                .contains("wasn't produced")
        );
    }

    #[test]
    fn json_from_fenced_block_and_fields() {
        let r = reply(
            "Here you go:\n```json\n{\"name\": \"Ada\", \"age\": \"36\", \"tags\": [\"x\"]}\n```",
        );
        let spec = GraderSpec {
            fields: Some(
                [
                    ("name".to_string(), json!("ada")),
                    ("age".to_string(), json!(36)),
                    ("tags.0".to_string(), json!("x")),
                ]
                .into(),
            ),
            ..g(GraderType::JsonFields)
        };
        let o = evaluate(&spec, &r).unwrap();
        assert_eq!(o.status, GraderStatus::Pass, "{}", o.detail);
        let spec = GraderSpec {
            fields: Some(
                [
                    ("name".to_string(), json!("Bob")),
                    ("age".to_string(), json!(36)),
                ]
                .into(),
            ),
            ..g(GraderType::JsonFields)
        };
        let o = evaluate(&spec, &r).unwrap();
        assert_eq!(o.status, GraderStatus::Fail);
        assert_eq!(o.score, 0.5);
    }

    #[test]
    fn json_schema() {
        let spec = GraderSpec {
            schema: Some(
                json!({"type": "object", "required": ["id"], "properties": {"id": {"type": "integer"}}}),
            ),
            ..g(GraderType::JsonSchema)
        };
        assert_eq!(
            evaluate(&spec, &reply("{\"id\": 3}")).unwrap().status,
            GraderStatus::Pass
        );
        assert_eq!(
            evaluate(&spec, &reply("{\"id\": \"3\"}")).unwrap().status,
            GraderStatus::Fail
        );
        assert_eq!(
            evaluate(&spec, &reply("nope")).unwrap().status,
            GraderStatus::Fail
        );
    }

    #[test]
    fn deferred_graders() {
        assert!(evaluate(&g(GraderType::LlmJudge), &reply("x")).is_none());
        assert!(evaluate(&g(GraderType::Command), &reply("x")).is_none());
    }

    #[test]
    fn max_words_and_file_exists() {
        let spec = GraderSpec {
            max: Some(3),
            ..g(GraderType::MaxWords)
        };
        assert_eq!(
            evaluate(&spec, &reply("one two three")).unwrap().status,
            GraderStatus::Pass
        );
        assert_eq!(
            evaluate(&spec, &reply("one two three four"))
                .unwrap()
                .status,
            GraderStatus::Fail
        );
        let spec = GraderSpec {
            path: Some("a.txt".into()),
            ..g(GraderType::FileExists)
        };
        assert_eq!(
            evaluate(&spec, &reply("```file:a.txt\nx\n```"))
                .unwrap()
                .status,
            GraderStatus::Pass
        );
    }

    #[test]
    fn reply_files_refuse_escapes() {
        let a =
            reply("```file:../etc/passwd\nx\n```\n```file:/abs\ny\n```\n```file:ok.txt\nz\n```");
        assert_eq!(a.files.keys().collect::<Vec<_>>(), vec!["ok.txt"]);
    }
}
