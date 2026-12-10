//! A small model client: Anthropic's Messages API, anything that speaks the
//! OpenAI chat-completions protocol (OpenAI, vLLM, Ollama, LiteLLM, Azure
//! OpenAI…), and a fake for tests and demos.
//!
//! Models are named `provider/model`, e.g. `anthropic/claude-opus-5-5`,
//! `openai/gpt-5`, `openai-compatible/llama3.1:70b`, `fake/demo`.

mod anthropic;
mod fake;
mod openai;

pub use anthropic::AnthropicClient;
pub use fake::{FakeLlm, FakeRule, JUDGE_MARKER};
pub use openai::OpenAiClient;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

/// Who said a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

impl Message {
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: content.into(),
        }
    }
}

/// One request. No sampling parameters: current Claude models reject them,
/// and scores average over samples instead.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub system: Option<String>,
    pub messages: Vec<Message>,
    pub max_tokens: u32,
}

impl Request {
    pub fn new(system: Option<String>, user: impl Into<String>) -> Self {
        Self {
            system,
            messages: vec![Message::user(user)],
            max_tokens: 16_000,
        }
    }
}

/// Why the model stopped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    EndTurn,
    MaxTokens,
    /// The model declined. For a task run that's a *fail* (the skill led
    /// there), not an infrastructure error.
    Refusal,
    Other(String),
}

/// A finished completion.
#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    /// Concatenated text blocks only (thinking blocks are skipped).
    pub text: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub model: String,
    pub stop_reason: StopReason,
}

#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("model request failed: {0}")]
    Transport(String),
    #[error("the model provider returned HTTP {status}: {body}")]
    Http { status: u16, body: String },
    #[error("couldn't read the model's response: {0}")]
    Decode(String),
    #[error("{0}")]
    Config(String),
}

/// A chat model.
#[async_trait]
pub trait LlmClient: Send + Sync {
    /// `provider/model`, recorded with every result.
    fn model_id(&self) -> String;
    async fn complete(&self, req: &Request) -> Result<Completion, LlmError>;
}

/// How to reach a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelSpec {
    /// `anthropic`, `openai`, `openai-compatible` or `fake`.
    pub provider: String,
    pub model: String,
    /// Override the API base URL (vLLM, Ollama, a proxy, the sandbox gateway).
    #[serde(default)]
    pub base_url: Option<String>,
    /// The environment variable holding the API key. Keys are never stored in
    /// config files.
    #[serde(default)]
    pub api_key_env: Option<String>,
}

impl ModelSpec {
    /// Parse `provider/model`.
    pub fn parse(s: &str) -> Result<Self, LlmError> {
        let (provider, model) = s.split_once('/').ok_or_else(|| {
            LlmError::Config(format!(
                "`{s}`: models are named provider/model, e.g. anthropic/claude-opus-5-5"
            ))
        })?;
        let provider = provider.trim().to_ascii_lowercase();
        if !matches!(
            provider.as_str(),
            "anthropic" | "openai" | "openai-compatible" | "fake"
        ) {
            return Err(LlmError::Config(format!(
                "unknown provider `{provider}`; use anthropic, openai, openai-compatible or fake"
            )));
        }
        if model.trim().is_empty() {
            return Err(LlmError::Config(format!("`{s}` has no model name")));
        }
        Ok(Self {
            provider,
            model: model.trim().to_string(),
            base_url: None,
            api_key_env: None,
        })
    }

    pub fn id(&self) -> String {
        format!("{}/{}", self.provider, self.model)
    }

    fn key(&self, default_env: &str) -> Option<String> {
        let var = self.api_key_env.as_deref().unwrap_or(default_env);
        std::env::var(var).ok().filter(|v| !v.trim().is_empty())
    }

    /// Build a client. Fails if a required API key is missing.
    pub fn build(&self) -> Result<Arc<dyn LlmClient>, LlmError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(600))
            .connect_timeout(Duration::from_secs(15))
            .user_agent(concat!("skillsarena/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| LlmError::Config(e.to_string()))?;
        match self.provider.as_str() {
            "anthropic" => {
                let key = self.key("ANTHROPIC_API_KEY").ok_or_else(|| {
                    LlmError::Config(format!(
                        "{} needs an API key in {}",
                        self.id(),
                        self.api_key_env.as_deref().unwrap_or("ANTHROPIC_API_KEY")
                    ))
                })?;
                Ok(Arc::new(AnthropicClient::new(
                    http,
                    self.base_url.clone(),
                    key,
                    self.model.clone(),
                )))
            }
            "openai" => {
                let key = self.key("OPENAI_API_KEY").ok_or_else(|| {
                    LlmError::Config(format!(
                        "{} needs an API key in {}",
                        self.id(),
                        self.api_key_env.as_deref().unwrap_or("OPENAI_API_KEY")
                    ))
                })?;
                Ok(Arc::new(OpenAiClient::new(
                    http,
                    self.base_url.clone(),
                    Some(key),
                    self.model.clone(),
                    "openai",
                )))
            }
            "openai-compatible" => {
                let base = self.base_url.clone().ok_or_else(|| {
                    LlmError::Config(format!(
                        "{} needs a base_url (e.g. http://localhost:11434/v1 for Ollama)",
                        self.id()
                    ))
                })?;
                // Local servers usually need no key; send one only if configured.
                let key = self
                    .api_key_env
                    .as_deref()
                    .and_then(|v| std::env::var(v).ok());
                Ok(Arc::new(OpenAiClient::new(
                    http,
                    Some(base),
                    key,
                    self.model.clone(),
                    "openai-compatible",
                )))
            }
            "fake" => Ok(Arc::new(FakeLlm::named(&self.model))),
            other => Err(LlmError::Config(format!("unknown provider `{other}`"))),
        }
    }
}

/// Retry transient failures (429, 5xx, 529 overloaded, connection errors)
/// with exponential backoff, honouring `retry-after`.
pub(crate) async fn send_with_retry(
    build: impl Fn() -> reqwest::RequestBuilder,
) -> Result<reqwest::Response, LlmError> {
    let mut delay = Duration::from_millis(800);
    let mut last = LlmError::Transport("no attempt made".into());
    for attempt in 0..4 {
        if attempt > 0 {
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(Duration::from_secs(20));
        }
        match build().send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    return Ok(resp);
                }
                let retry_after = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .map(Duration::from_secs);
                let body = resp.text().await.unwrap_or_default();
                let body = body.chars().take(500).collect::<String>();
                last = LlmError::Http {
                    status: status.as_u16(),
                    body,
                };
                if status.as_u16() == 429 || status.is_server_error() {
                    if let Some(ra) = retry_after {
                        delay = ra.min(Duration::from_secs(30));
                    }
                    continue;
                }
                return Err(last);
            }
            Err(e) => {
                last = LlmError::Transport(e.to_string());
                if e.is_connect() || e.is_timeout() || e.is_request() {
                    continue;
                }
                return Err(last);
            }
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_model_specs() {
        let m = ModelSpec::parse("anthropic/claude-opus-5-5").unwrap();
        assert_eq!(m.provider, "anthropic");
        assert_eq!(m.model, "claude-opus-5-5");
        assert_eq!(
            ModelSpec::parse("openai-compatible/llama3.1:70b")
                .unwrap()
                .model,
            "llama3.1:70b"
        );
        assert!(ModelSpec::parse("claude").is_err());
        assert!(ModelSpec::parse("mystery/x").is_err());
    }

    #[test]
    fn missing_keys_are_config_errors() {
        let mut m = ModelSpec::parse("anthropic/x").unwrap();
        m.api_key_env = Some("SKILLSARENA_TEST_DEFINITELY_UNSET".into());
        assert!(matches!(m.build(), Err(LlmError::Config(_))));
        let m = ModelSpec::parse("openai-compatible/x").unwrap();
        assert!(matches!(m.build(), Err(LlmError::Config(_))));
    }
}
