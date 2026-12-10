//! The model API runner: the skill goes into the model's context, the task's
//! files are attached to the message, and output files come back as fenced
//! `file:<path>` blocks.

use crate::llm::{LlmClient, Request, StopReason};
use crate::{Runner, TaskContext, TaskRun};
use async_trait::async_trait;
use skillsarena_core::challenge::RunnerKind;
use skillsarena_core::grader::Artifacts;
use std::sync::Arc;
use std::time::Instant;

/// Reference files larger than this aren't inlined into the context.
const MAX_INLINE_FILE: usize = 64 * 1024;

pub struct LlmApiRunner {
    client: Arc<dyn LlmClient>,
}

impl LlmApiRunner {
    pub fn new(client: Arc<dyn LlmClient>) -> Self {
        Self { client }
    }

    /// The system prompt: an agent with exactly one skill available.
    pub fn system_prompt(ctx: &TaskContext<'_>) -> String {
        let mut s = String::from(
            "You are an AI agent working in a user's project. You have one skill installed; \
             when it applies to the request, follow its instructions.\n\n",
        );
        s.push_str(&format!(
            "<skill name=\"{}\">\n{}\n",
            ctx.skill.name,
            ctx.skill.skill_md.trim()
        ));
        for (path, bytes) in &ctx.skill.files {
            if bytes.len() > MAX_INLINE_FILE {
                continue;
            }
            if let Ok(text) = std::str::from_utf8(bytes) {
                s.push_str(&format!(
                    "\n<skill-file path=\"{path}\">\n{}\n</skill-file>\n",
                    text.trim_end()
                ));
            }
        }
        s.push_str("</skill>\n\n");
        s.push_str(
            "You can't run tools. When the user expects a file, write each file you produce as a fenced block \
             whose info string is `file:` followed by the path, for example:\n\n```file:out.csv\ndate,amount\n```\n\n\
             Write the complete file content in the block.",
        );
        s
    }

    /// The user message: the task prompt plus its attached files.
    pub fn user_message(ctx: &TaskContext<'_>) -> String {
        let mut m = ctx.task.prompt.trim().to_string();
        for f in &ctx.task.files {
            let name = f.rsplit('/').next().unwrap_or(f);
            match ctx.challenge.file_text(f) {
                Some(text) => m.push_str(&format!(
                    "\n\n<file path=\"{name}\">\n{}\n</file>",
                    text.trim_end()
                )),
                None => m.push_str(&format!(
                    "\n\n<file path=\"{name}\">(binary file, not shown)</file>"
                )),
            }
        }
        m
    }
}

#[async_trait]
impl Runner for LlmApiRunner {
    fn kind(&self) -> RunnerKind {
        RunnerKind::Llm
    }

    fn profile(&self) -> String {
        format!("llm:{}", self.client.model_id())
    }

    async fn run_task(&self, ctx: &TaskContext<'_>) -> TaskRun {
        let req = Request::new(Some(Self::system_prompt(ctx)), Self::user_message(ctx));
        let start = Instant::now();
        let timeout = std::time::Duration::from_secs(ctx.challenge.spec.runner.timeout_secs);
        let result = tokio::time::timeout(timeout, self.client.complete(&req)).await;
        let latency_ms = start.elapsed().as_millis() as u64;
        match result {
            Err(_) => TaskRun {
                latency_ms,
                error: Some(format!(
                    "the model didn't answer within {}s",
                    timeout.as_secs()
                )),
                ..Default::default()
            },
            Ok(Err(e)) => TaskRun {
                latency_ms,
                error: Some(e.to_string()),
                ..Default::default()
            },
            Ok(Ok(c)) => TaskRun {
                artifacts: Artifacts::from_reply(&c.text),
                tokens_in: c.input_tokens,
                tokens_out: c.output_tokens,
                latency_ms,
                refused: c.stop_reason == StopReason::Refusal,
                ..Default::default()
            },
        }
    }
}
