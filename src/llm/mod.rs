mod anthropic;
mod openai;

use std::sync::Arc;

pub use anthropic::AnthropicProvider;
pub use openai::OpenAiProvider;

use async_trait::async_trait;

use crate::config::{Config, LlmProviderType};

#[derive(Debug, Clone)]
pub struct LlmResponse {
    pub content: String,
    pub input_tokens: u32,
    pub output_tokens: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("API request failed: {0}")]
    RequestFailed(String),
    #[error("Invalid response: {0}")]
    InvalidResponse(String),
    #[error("Rate limited")]
    RateLimited,
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn complete(&self, system_prompt: &str, user_message: &str) -> Result<LlmResponse, LlmError>;
}

pub fn create_llm_provider(config: &Config) -> Result<Arc<dyn LlmProvider>, Box<dyn std::error::Error>> {
    match config.llm_provider {
        LlmProviderType::OpenAi => {
            let api_key = config.openai_api_key.clone().expect("OpenAI API key required");
            Ok(Arc::new(OpenAiProvider::new(api_key)))
        }
        LlmProviderType::Anthropic => {
            let api_key = config.anthropic_api_key.clone().expect("Anthropic API key required");
            Ok(Arc::new(AnthropicProvider::new(api_key)))
        }
    }
}
