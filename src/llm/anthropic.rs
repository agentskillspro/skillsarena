use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use super::{LlmError, LlmProvider, LlmResponse};

pub struct AnthropicProvider {
    client: Client,
    api_key: String,
}

impl AnthropicProvider {
    pub fn new(api_key: String) -> Self {
        Self {
            client: Client::new(),
            api_key,
        }
    }
}

#[derive(Debug, Serialize)]
struct MessagesRequest {
    model: String,
    max_tokens: u32,
    system: String,
    messages: Vec<Message>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Message {
    role: String,
    content: String,
}

#[derive(Debug, Deserialize)]
struct MessagesResponse {
    content: Vec<ContentBlock>,
    usage: Usage,
}

#[derive(Debug, Deserialize)]
struct ContentBlock {
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Usage {
    input_tokens: u32,
    output_tokens: u32,
}

#[derive(Debug, Deserialize)]
struct ErrorResponse {
    error: ErrorDetail,
}

#[derive(Debug, Deserialize)]
struct ErrorDetail {
    message: String,
}

impl AnthropicProvider {
    async fn make_request(&self, request: MessagesRequest) -> Result<LlmResponse, LlmError> {
        let response = self
            .client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .await
            .map_err(|e| LlmError::RequestFailed(e.to_string()))?;

        let status = response.status();

        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(LlmError::RateLimited);
        }

        let body = response
            .text()
            .await
            .map_err(|e| LlmError::RequestFailed(e.to_string()))?;

        if !status.is_success() {
            let error: ErrorResponse = serde_json::from_str(&body)
                .map_err(|_| LlmError::RequestFailed(format!("HTTP {}: {}", status, body)))?;
            return Err(LlmError::RequestFailed(error.error.message));
        }

        let messages_response: MessagesResponse = serde_json::from_str(&body)
            .map_err(|e| LlmError::InvalidResponse(e.to_string()))?;

        let content = messages_response
            .content
            .first()
            .and_then(|c| c.text.clone())
            .ok_or_else(|| LlmError::InvalidResponse("No content in response".to_string()))?;

        Ok(LlmResponse {
            content,
            input_tokens: messages_response.usage.input_tokens,
            output_tokens: messages_response.usage.output_tokens,
        })
    }
}

#[async_trait]
impl LlmProvider for AnthropicProvider {
    async fn complete(&self, system_prompt: &str, user_message: &str) -> Result<LlmResponse, LlmError> {
        let request = MessagesRequest {
            model: "claude-3-5-haiku-latest".to_string(),
            max_tokens: 1024,
            system: system_prompt.to_string(),
            messages: vec![Message {
                role: "user".to_string(),
                content: user_message.to_string(),
            }],
        };

        self.make_request(request).await
    }

    async fn complete_json_raw(&self, system_prompt: &str, user_message: &str) -> Result<LlmResponse, LlmError> {
        // Anthropic doesn't have native JSON mode, so we use prompt engineering
        let json_system_prompt = format!(
            "{}\n\nIMPORTANT: You must respond with valid JSON only. No markdown, no explanation, no code blocks - just the raw JSON object.",
            system_prompt
        );

        let request = MessagesRequest {
            model: "claude-3-5-haiku-latest".to_string(),
            max_tokens: 1024,
            system: json_system_prompt,
            messages: vec![Message {
                role: "user".to_string(),
                content: user_message.to_string(),
            }],
        };

        self.make_request(request).await
    }
}
