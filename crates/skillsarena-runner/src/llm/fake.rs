//! A fake model for tests, CI, screenshots and trying skillsarena without an
//! API key. Deterministic, free and offline.
//!
//! - `fake/echo`: replies with the user message.
//! - `fake/error`: every call fails (to prove errors void runs).
//! - `fake/<anything else>`: replies from rules, else "Done.". Rules come from
//!   [`FakeLlm::with_rules`] or the JSON file named by `SKILLSARENA_FAKE_REPLIES`
//!   (`[{"match": "...", "skill_contains": "...", "reply": "..."}]`).
//!
//! Judge and router calls are recognised and answered plausibly: the judge
//! returns a score, the router picks the skill whose description best
//! overlaps the prompt (pruf's overlap measure).

use super::{Completion, LlmClient, LlmError, Request, StopReason};
use async_trait::async_trait;
use serde::Deserialize;

/// A canned reply.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct FakeRule {
    /// Substring of the user message.
    #[serde(rename = "match")]
    pub matches: String,
    /// Only when the system prompt (which carries the skill) contains this.
    #[serde(default)]
    pub skill_contains: Option<String>,
    pub reply: String,
    /// For judge calls: the score to return.
    #[serde(default)]
    pub score: Option<f64>,
}

pub struct FakeLlm {
    name: String,
    rules: Vec<FakeRule>,
}

/// Marker the judge puts in its system prompt; lets the fake recognise it.
pub const JUDGE_MARKER: &str = "You are grading the output of an AI agent";
const ROUTER_MARKER: &str = "You are a skill router";

impl FakeLlm {
    pub fn named(name: &str) -> Self {
        let rules = std::env::var("SKILLSARENA_FAKE_REPLIES")
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        Self {
            name: name.into(),
            rules,
        }
    }

    pub fn with_rules(name: &str, rules: Vec<FakeRule>) -> Self {
        Self {
            name: name.into(),
            rules,
        }
    }

    fn rule(&self, system: &str, user: &str) -> Option<&FakeRule> {
        self.rules.iter().find(|r| {
            user.contains(&r.matches)
                && r.skill_contains
                    .as_deref()
                    .is_none_or(|s| system.contains(s))
        })
    }

    fn route(user: &str) -> String {
        // Parse pruf's arena prompt: `### /slug` entries with descriptions.
        let prompt = user
            .split("## User Prompt")
            .nth(1)
            .unwrap_or("")
            .split("## Instructions")
            .next()
            .unwrap_or("");
        let mut best: Option<(f64, String)> = None;
        let mut slug = None;
        for line in user.lines() {
            if let Some(s) = line.strip_prefix("### /") {
                slug = Some(s.trim().to_string());
            } else if let (Some(s), Some(desc)) = (&slug, line.strip_prefix("**Description:** ")) {
                let score = pruf_core::skill_overlap(desc, prompt, &[]);
                if best.as_ref().is_none_or(|(b, _)| score > *b) {
                    best = Some((score, s.clone()));
                }
            }
        }
        match best {
            Some((score, s)) if score >= 0.12 => format!("/{s}"),
            _ => "none".into(),
        }
    }
}

#[async_trait]
impl LlmClient for FakeLlm {
    fn model_id(&self) -> String {
        format!("fake/{}", self.name)
    }

    async fn complete(&self, req: &Request) -> Result<Completion, LlmError> {
        if self.name == "error" {
            return Err(LlmError::Transport("fake/error always fails".into()));
        }
        let system = req.system.clone().unwrap_or_default();
        let user = req
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let text = if self.name == "echo" {
            user.clone()
        } else if system.contains(JUDGE_MARKER) {
            let score = self
                .rule(&system, &user)
                .and_then(|r| r.score)
                .unwrap_or(0.8);
            format!(
                "{{\"score\": {score}, \"reason\": \"fake judge: the output meets most of the rubric\"}}"
            )
        } else if user.contains(ROUTER_MARKER) || system.contains(ROUTER_MARKER) {
            Self::route(&user)
        } else if let Some(r) = self.rule(&system, &user) {
            r.reply.clone()
        } else {
            "Done.".into()
        };
        let input_tokens = ((system.len() + user.len()) / 4) as u64;
        let output_tokens = (text.len() / 4).max(1) as u64;
        Ok(Completion {
            text,
            input_tokens,
            output_tokens,
            model: self.model_id(),
            stop_reason: StopReason::EndTurn,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rules_and_markers() {
        let f = FakeLlm::with_rules(
            "t",
            vec![FakeRule {
                matches: "orders.csv".into(),
                skill_contains: Some("ISO".into()),
                reply: "ok".into(),
                score: None,
            }],
        );
        let r = f
            .complete(&Request::new(Some("use ISO".into()), "fix orders.csv"))
            .await
            .unwrap();
        assert_eq!(r.text, "ok");
        let r = f
            .complete(&Request::new(Some("nope".into()), "fix orders.csv"))
            .await
            .unwrap();
        assert_eq!(r.text, "Done.");
        let r = f
            .complete(&Request::new(Some(JUDGE_MARKER.into()), "x"))
            .await
            .unwrap();
        assert!(r.text.contains("\"score\""));
        assert!(
            FakeLlm::named("error")
                .complete(&Request::new(None, "x"))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn routes_by_overlap() {
        let prompt = "You are a skill router.\n\n## Available Skills\n\n### /error-triage\n**Name:** error-triage\n**Description:** Classify production errors and stack traces by severity\n\n### /log-summary\n**Name:** log-summary\n**Description:** Summarise web server access logs over a time window\n\n## User Prompt\n\ntriage this stack trace error\n\n## Instructions\n\nWhich?";
        let r = FakeLlm::named("x")
            .complete(&Request::new(None, prompt))
            .await
            .unwrap();
        assert_eq!(r.text, "/error-triage");
    }
}
