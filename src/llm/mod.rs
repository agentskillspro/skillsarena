mod anthropic;
mod openai;

use std::sync::Arc;

pub use anthropic::AnthropicProvider;
pub use openai::OpenAiProvider;

use async_trait::async_trait;
use serde::de::DeserializeOwned;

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
    #[error("JSON parsing failed: {0}")]
    JsonParseFailed(String),
    #[error("Rate limited")]
    RateLimited,
}

#[async_trait]
pub trait LlmProvider: Send + Sync {
    /// Standard text completion
    async fn complete(&self, system_prompt: &str, user_message: &str) -> Result<LlmResponse, LlmError>;

    /// JSON-focused completion - instructs the model to output valid JSON
    /// Returns raw JSON string for parsing
    async fn complete_json_raw(&self, system_prompt: &str, user_message: &str) -> Result<LlmResponse, LlmError>;
}

/// Helper function to parse JSON from LLM response
/// Handles common issues like markdown code blocks
pub fn parse_json_response<T: DeserializeOwned>(content: &str) -> Result<T, LlmError> {
    // Try direct parsing first
    if let Ok(parsed) = serde_json::from_str(content) {
        return Ok(parsed);
    }

    // Try extracting from markdown code blocks
    let json_str = extract_json_from_markdown(content);

    serde_json::from_str(&json_str)
        .map_err(|e| LlmError::JsonParseFailed(format!("Failed to parse JSON: {}. Content: {}", e, &content[..content.len().min(200)])))
}

/// Extract JSON from markdown code blocks if present
fn extract_json_from_markdown(content: &str) -> String {
    // Try to find ```json ... ``` blocks
    if let Some(start) = content.find("```json") {
        let after_marker = &content[start + 7..];
        if let Some(end) = after_marker.find("```") {
            return after_marker[..end].trim().to_string();
        }
    }

    // Try to find ``` ... ``` blocks (without json marker)
    if let Some(start) = content.find("```") {
        let after_marker = &content[start + 3..];
        if let Some(end) = after_marker.find("```") {
            let block = after_marker[..end].trim();
            // Check if it looks like JSON
            if block.starts_with('{') || block.starts_with('[') {
                return block.to_string();
            }
        }
    }

    // Try to find just { ... } or [ ... ]
    if let Some(start) = content.find('{') {
        if let Some(end) = content.rfind('}') {
            if end > start {
                return content[start..=end].to_string();
            }
        }
    }

    content.to_string()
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
