//! The LLM judge for `llm_judge` graders.
//!
//! Asks a model for `{"score": 0..1, "reason": "..."}`. One retry on a
//! transport or parse failure, then the grader is an *error*: a judge that
//! can't answer never passes anything.

use crate::llm::JUDGE_MARKER;
use crate::llm::{LlmClient, Request};
use skillsarena_core::grader::{Artifacts, GraderOutcome, extract_json};
use std::sync::Arc;

pub struct Judge {
    client: Arc<dyn LlmClient>,
}

/// Largest output file shown to the judge.
const MAX_FILE: usize = 32 * 1024;

impl Judge {
    pub fn new(client: Arc<dyn LlmClient>) -> Self {
        Self { client }
    }

    pub fn model_id(&self) -> String {
        self.client.model_id()
    }

    fn prompt(task_prompt: &str, rubric: &str, artifacts: &Artifacts) -> (String, String) {
        let system = format!(
            "{JUDGE_MARKER}. Judge only against the rubric. Be strict and consistent: a score of 1 means \
             the rubric is fully met, 0 means not at all. Reply with JSON only: \
             {{\"score\": <number 0-1>, \"reason\": \"<one sentence>\"}}"
        );
        let mut user = format!(
            "## Task the agent was given\n\n{task_prompt}\n\n## Rubric\n\n{rubric}\n\n## The agent's reply\n\n{}\n",
            artifacts.final_text
        );
        for (path, bytes) in &artifacts.files {
            let text = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_FILE)]);
            user.push_str(&format!(
                "\n## File the agent produced: {path}\n\n```\n{text}\n```\n"
            ));
        }
        (system, user)
    }

    /// Grade `artifacts` against `rubric`.
    pub async fn grade(
        &self,
        task_prompt: &str,
        rubric: &str,
        pass_at: f64,
        required: bool,
        artifacts: &Artifacts,
    ) -> (GraderOutcome, u64, u64) {
        let (system, user) = Self::prompt(task_prompt, rubric, artifacts);
        let req = Request {
            max_tokens: 2_000,
            ..Request::new(Some(system), user)
        };
        let mut last_err = String::new();
        let (mut tin, mut tout) = (0, 0);
        for _ in 0..2 {
            match self.client.complete(&req).await {
                Err(e) => last_err = e.to_string(),
                Ok(c) => {
                    tin += c.input_tokens;
                    tout += c.output_tokens;
                    match extract_json(&c.text) {
                        Ok(v) => match v["score"].as_f64() {
                            Some(score) => {
                                let reason = v["reason"].as_str().unwrap_or("").to_string();
                                return (
                                    GraderOutcome::scored(
                                        "llm_judge",
                                        required,
                                        score,
                                        pass_at,
                                        reason,
                                    ),
                                    tin,
                                    tout,
                                );
                            }
                            None => last_err = "the judge's reply had no score".into(),
                        },
                        Err(_) => {
                            last_err = format!(
                                "the judge didn't reply with JSON: {}",
                                crate::excerpt(&c.text, 120)
                            )
                        }
                    }
                }
            }
        }
        (
            GraderOutcome::error(
                "llm_judge",
                required,
                format!("judge unavailable: {last_err}"),
            ),
            tin,
            tout,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::FakeLlm;
    use skillsarena_core::grader::GraderStatus;

    #[tokio::test]
    async fn judge_scores_and_fails_closed() {
        let j = Judge::new(Arc::new(FakeLlm::named("demo")));
        let (o, _, _) = j.grade("t", "r", 0.7, true, &Artifacts::default()).await;
        assert_eq!(o.status, GraderStatus::Pass);
        assert!((o.score - 0.8).abs() < 1e-9);

        let j = Judge::new(Arc::new(FakeLlm::named("error")));
        let (o, _, _) = j.grade("t", "r", 0.7, false, &Artifacts::default()).await;
        assert_eq!(o.status, GraderStatus::Error);
        assert_eq!(o.score, 0.0);

        // A judge that rambles instead of answering JSON is an error, not a pass.
        let j = Judge::new(Arc::new(FakeLlm::named("echo")));
        let (o, _, _) = j.grade("t", "r", 0.7, true, &Artifacts::default()).await;
        assert_eq!(o.status, GraderStatus::Error);
    }
}
