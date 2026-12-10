//! OpenAI chat completions, and every server that speaks the same protocol
//! (vLLM, Ollama, LiteLLM, LM Studio, Azure OpenAI behind a proxy…).

use super::{Completion, LlmClient, LlmError, Request, StopReason, send_with_retry};
use async_trait::async_trait;
use serde_json::{Value, json};

const DEFAULT_BASE: &str = "https://api.openai.com/v1";

pub struct OpenAiClient {
    http: reqwest::Client,
    base: String,
    key: Option<String>,
    model: String,
    provider: &'static str,
}

impl OpenAiClient {
    pub fn new(
        http: reqwest::Client,
        base: Option<String>,
        key: Option<String>,
        model: String,
        provider: &'static str,
    ) -> Self {
        let base = base
            .unwrap_or_else(|| DEFAULT_BASE.into())
            .trim_end_matches('/')
            .to_string();
        Self {
            http,
            base,
            key,
            model,
            provider,
        }
    }

    fn body(&self, req: &Request) -> Value {
        let mut messages = Vec::new();
        if let Some(system) = &req.system {
            messages.push(json!({"role": "system", "content": system}));
        }
        for m in &req.messages {
            messages.push(json!({"role": m.role, "content": m.content}));
        }
        // `max_tokens` is the field every compatible server understands.
        json!({"model": self.model, "messages": messages, "max_tokens": req.max_tokens.max(1)})
    }
}

pub(crate) fn parse(
    v: &Value,
    provider: &str,
    fallback_model: &str,
) -> Result<Completion, LlmError> {
    let choice = v["choices"]
        .get(0)
        .ok_or_else(|| LlmError::Decode("no choices".into()))?;
    let msg = &choice["message"];
    let text = match &msg["content"] {
        Value::String(s) => s.clone(),
        // Some servers return content parts.
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    };
    let refused = msg["refusal"].as_str().is_some_and(|r| !r.is_empty());
    let stop_reason = match (refused, choice["finish_reason"].as_str()) {
        (true, _) | (_, Some("content_filter")) => StopReason::Refusal,
        (_, Some("stop")) => StopReason::EndTurn,
        (_, Some("length")) => StopReason::MaxTokens,
        (_, Some(other)) => StopReason::Other(other.into()),
        (_, None) => StopReason::EndTurn,
    };
    Ok(Completion {
        text,
        input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0),
        output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0),
        model: format!(
            "{provider}/{}",
            v["model"].as_str().unwrap_or(fallback_model)
        ),
        stop_reason,
    })
}

#[async_trait]
impl LlmClient for OpenAiClient {
    fn model_id(&self) -> String {
        format!("{}/{}", self.provider, self.model)
    }

    async fn complete(&self, req: &Request) -> Result<Completion, LlmError> {
        let body = self.body(req);
        let url = format!("{}/chat/completions", self.base);
        let resp = send_with_retry(|| {
            let b = self.http.post(&url).json(&body);
            match &self.key {
                Some(k) => b.bearer_auth(k),
                None => b,
            }
        })
        .await?;
        let v: Value = resp
            .json()
            .await
            .map_err(|e| LlmError::Decode(e.to_string()))?;
        parse(&v, self.provider, &self.model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_chat_completion() {
        let v = json!({
            "model": "llama3.1:70b",
            "choices": [{"message": {"role": "assistant", "content": "hi"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 7, "completion_tokens": 2}
        });
        let c = parse(&v, "openai-compatible", "x").unwrap();
        assert_eq!(c.text, "hi");
        assert_eq!((c.input_tokens, c.output_tokens), (7, 2));
        assert_eq!(c.model, "openai-compatible/llama3.1:70b");
        assert_eq!(c.stop_reason, StopReason::EndTurn);
    }

    #[test]
    fn refusals() {
        let v = json!({"choices": [{"message": {"content": null, "refusal": "no"}, "finish_reason": "stop"}]});
        assert_eq!(
            parse(&v, "openai", "m").unwrap().stop_reason,
            StopReason::Refusal
        );
        let v =
            json!({"choices": [{"message": {"content": ""}, "finish_reason": "content_filter"}]});
        assert_eq!(
            parse(&v, "openai", "m").unwrap().stop_reason,
            StopReason::Refusal
        );
    }

    #[test]
    fn system_goes_first() {
        let c = OpenAiClient::new(reqwest::Client::new(), None, None, "m".into(), "openai");
        let b = c.body(&Request::new(Some("sys".into()), "hi"));
        assert_eq!(b["messages"][0]["role"], "system");
        assert_eq!(b["messages"][1]["content"], "hi");
    }
}
