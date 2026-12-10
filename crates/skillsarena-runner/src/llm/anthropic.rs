//! Anthropic Messages API.

use super::{Completion, LlmClient, LlmError, Request, StopReason, send_with_retry};
use async_trait::async_trait;
use serde_json::{Value, json};

const DEFAULT_BASE: &str = "https://api.anthropic.com";

pub struct AnthropicClient {
    http: reqwest::Client,
    base: String,
    key: String,
    model: String,
}

impl AnthropicClient {
    pub fn new(http: reqwest::Client, base: Option<String>, key: String, model: String) -> Self {
        let base = base
            .unwrap_or_else(|| DEFAULT_BASE.into())
            .trim_end_matches('/')
            .to_string();
        Self {
            http,
            base,
            key,
            model,
        }
    }

    fn body(&self, req: &Request) -> Value {
        let messages: Vec<Value> = req
            .messages
            .iter()
            .map(|m| json!({"role": m.role, "content": m.content}))
            .collect();
        let mut body =
            json!({"model": self.model, "max_tokens": req.max_tokens.max(1), "messages": messages});
        if let Some(system) = &req.system {
            body["system"] = json!(system);
        }
        body
    }
}

/// Read a Messages API response: text blocks only, usage, stop reason.
pub(crate) fn parse(v: &Value, fallback_model: &str) -> Result<Completion, LlmError> {
    let blocks = v["content"]
        .as_array()
        .ok_or_else(|| LlmError::Decode("no content array".into()))?;
    let text = blocks
        .iter()
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect::<Vec<_>>()
        .join("");
    let stop_reason = match v["stop_reason"].as_str() {
        Some("end_turn") | Some("stop_sequence") => StopReason::EndTurn,
        Some("max_tokens") => StopReason::MaxTokens,
        Some("refusal") => StopReason::Refusal,
        Some(other) => StopReason::Other(other.into()),
        None => StopReason::Other("unknown".into()),
    };
    Ok(Completion {
        text,
        input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0)
            + v["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0)
            + v["usage"]["cache_creation_input_tokens"]
                .as_u64()
                .unwrap_or(0),
        output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
        model: format!(
            "anthropic/{}",
            v["model"].as_str().unwrap_or(fallback_model)
        ),
        stop_reason,
    })
}

#[async_trait]
impl LlmClient for AnthropicClient {
    fn model_id(&self) -> String {
        format!("anthropic/{}", self.model)
    }

    async fn complete(&self, req: &Request) -> Result<Completion, LlmError> {
        let body = self.body(req);
        let url = format!("{}/v1/messages", self.base);
        let resp = send_with_retry(|| {
            self.http
                .post(&url)
                .header("x-api-key", &self.key)
                .header("anthropic-version", "2023-06-01")
                .json(&body)
        })
        .await?;
        let v: Value = resp
            .json()
            .await
            .map_err(|e| LlmError::Decode(e.to_string()))?;
        parse(&v, &self.model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_thinking_and_reads_usage() {
        let v = json!({
            "model": "claude-opus-5-5",
            "content": [
                {"type": "thinking", "thinking": "secret reasoning"},
                {"type": "text", "text": "Hello"},
                {"type": "text", "text": " world"}
            ],
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 10, "output_tokens": 5, "cache_read_input_tokens": 2}
        });
        let c = parse(&v, "x").unwrap();
        assert_eq!(c.text, "Hello world");
        assert_eq!(c.input_tokens, 12);
        assert_eq!(c.output_tokens, 5);
        assert_eq!(c.stop_reason, StopReason::EndTurn);
        assert_eq!(c.model, "anthropic/claude-opus-5-5");
    }

    #[test]
    fn refusal_is_recognised() {
        let v = json!({"content": [], "stop_reason": "refusal", "usage": {}});
        assert_eq!(parse(&v, "m").unwrap().stop_reason, StopReason::Refusal);
    }

    #[test]
    fn request_has_no_sampling_params() {
        let c = AnthropicClient::new(
            reqwest::Client::new(),
            None,
            "k".into(),
            "claude-opus-5-5".into(),
        );
        let b = c.body(&Request::new(Some("sys".into()), "hi"));
        assert!(b.get("temperature").is_none());
        assert!(b.get("top_p").is_none());
        assert_eq!(b["system"], "sys");
        assert_eq!(b["max_tokens"], 16000);
    }
}
