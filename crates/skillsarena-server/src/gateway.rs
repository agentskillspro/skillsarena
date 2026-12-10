//! The model gateway for sandboxed agent runs.
//!
//! Inside the sandbox, Claude Code's `ANTHROPIC_BASE_URL` points here and its
//! API key is a one-run lease token. The gateway swaps in the real key,
//! forwards `/v1/messages`, meters tokens from the (streamed) response, and
//! refuses requests once the run's budget is spent. Real keys never enter a
//! sandbox, and the sandbox needs no other network access.

use crate::state::AppState;
use async_trait::async_trait;
use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use dashmap::DashMap;
use futures::StreamExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

struct Lease {
    budget: u64,
    used_in: AtomicU64,
    used_out: AtomicU64,
    expires: Instant,
}

pub struct Gateway {
    leases: DashMap<String, Arc<Lease>>,
    /// The URL the sandbox uses to reach `/internal/gateway`.
    public_base: String,
    upstream: String,
    key: Option<String>,
    http: reqwest::Client,
}

/// Longest a lease lives (longer than any run timeout).
const LEASE_TTL: Duration = Duration::from_secs(1800);

impl Gateway {
    pub fn new(public_base: String, upstream: String, key: Option<String>) -> Self {
        Self {
            leases: DashMap::new(),
            public_base: public_base.trim_end_matches('/').to_string(),
            upstream: upstream.trim_end_matches('/').to_string(),
            key,
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .build()
                .expect("static client"),
        }
    }

    fn lease(&self, token: &str) -> Option<Arc<Lease>> {
        let l = self.leases.get(&crate::db::hash_secret(token))?.clone();
        (l.expires > Instant::now()).then_some(l)
    }
}

#[async_trait]
impl skillsarena_runner::agent::Gateway for Gateway {
    async fn open(&self, budget_tokens: u64) -> Result<(String, Vec<(String, String)>), String> {
        if self.key.is_none() {
            return Err("no ANTHROPIC_API_KEY is configured for the agent runner".into());
        }
        self.leases.retain(|_, l| l.expires > Instant::now());
        let token = crate::db::secret("sarun");
        let id = crate::db::hash_secret(&token);
        self.leases.insert(
            id.clone(),
            Arc::new(Lease {
                budget: budget_tokens,
                used_in: AtomicU64::new(0),
                used_out: AtomicU64::new(0),
                expires: Instant::now() + LEASE_TTL,
            }),
        );
        Ok((
            id,
            vec![
                (
                    "ANTHROPIC_BASE_URL".into(),
                    format!("{}/internal/gateway", self.public_base),
                ),
                ("ANTHROPIC_API_KEY".into(), token),
            ],
        ))
    }

    async fn close(&self, lease_id: &str) -> (u64, u64) {
        self.leases
            .remove(lease_id)
            .map(|(_, l)| {
                (
                    l.used_in.load(Ordering::Relaxed),
                    l.used_out.load(Ordering::Relaxed),
                )
            })
            .unwrap_or((0, 0))
    }
}

fn anthropic_error(status: StatusCode, kind: &str, message: &str) -> Response {
    (
        status,
        axum::Json(
            serde_json::json!({"type": "error", "error": {"type": kind, "message": message}}),
        ),
    )
        .into_response()
}

/// Pull usage out of one SSE `data:` payload or a whole JSON body.
fn meter(lease: &Lease, v: &serde_json::Value) {
    let usage = match v["type"].as_str() {
        Some("message_start") => &v["message"]["usage"],
        _ => &v["usage"],
    };
    let input: u64 = [
        "input_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ]
    .iter()
    .map(|k| usage[*k].as_u64().unwrap_or(0))
    .sum();
    if input > 0 && v["type"] != "message_delta" {
        lease.used_in.fetch_add(input, Ordering::Relaxed);
    }
    if let Some(out) = usage["output_tokens"].as_u64() {
        // message_delta carries the running output total; message_start a placeholder.
        if v["type"] == "message_delta" || v["type"] == "message" || v["type"].is_null() {
            lease.used_out.fetch_add(out, Ordering::Relaxed);
        }
    }
}

/// `POST /internal/gateway/v1/{messages,messages/count_tokens}`
pub async fn proxy(
    State(state): State<AppState>,
    Path(path): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(gw) = state.gateway.clone() else {
        return anthropic_error(
            StatusCode::NOT_FOUND,
            "not_found_error",
            "the gateway is off",
        );
    };
    if !matches!(path.as_str(), "v1/messages" | "v1/messages/count_tokens") {
        return anthropic_error(
            StatusCode::NOT_FOUND,
            "not_found_error",
            "only the Messages API is available here",
        );
    }
    let token = headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .or_else(|| {
            headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Bearer "))
                .map(str::to_string)
        });
    let Some(lease) = token.as_deref().and_then(|t| gw.lease(t)) else {
        return anthropic_error(
            StatusCode::UNAUTHORIZED,
            "authentication_error",
            "unknown or expired run token",
        );
    };
    let metered = path == "v1/messages";
    if metered
        && lease.used_in.load(Ordering::Relaxed) + lease.used_out.load(Ordering::Relaxed)
            >= lease.budget
    {
        return anthropic_error(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limit_error",
            "this run has used its token budget",
        );
    }
    let Some(key) = gw.key.clone() else {
        return anthropic_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "api_error",
            "no upstream key",
        );
    };
    let mut req = gw
        .http
        .post(format!("{}/{path}", gw.upstream))
        .header("x-api-key", key)
        .header("content-type", "application/json")
        .body(body);
    for h in ["anthropic-version", "anthropic-beta", "accept"] {
        if let Some(v) = headers.get(h) {
            req = req.header(h, v.clone());
        }
    }
    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return anthropic_error(
                StatusCode::BAD_GATEWAY,
                "api_error",
                &format!("upstream: {e}"),
            );
        }
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let streaming = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|c| c.starts_with("text/event-stream"));
    let content_type = resp.headers().get("content-type").cloned();

    let body = if streaming && metered {
        let lease = lease.clone();
        let mut buf = String::new();
        let stream = resp.bytes_stream().map(move |chunk| {
            if let Ok(bytes) = &chunk {
                buf.push_str(&String::from_utf8_lossy(bytes));
                while let Some(i) = buf.find('\n') {
                    let line: String = buf.drain(..=i).collect();
                    if let Some(data) = line.trim().strip_prefix("data:")
                        && let Ok(v) = serde_json::from_str::<serde_json::Value>(data.trim())
                    {
                        meter(&lease, &v);
                    }
                }
            }
            chunk
        });
        Body::from_stream(stream)
    } else {
        let bytes = resp.bytes().await.unwrap_or_default();
        if metered && let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            meter(&lease, &v);
        }
        Body::from(bytes)
    };
    let mut out = Response::builder().status(status);
    if let Some(ct) = content_type {
        out = out.header("content-type", ct);
    }
    out.body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn meters_streams_and_bodies() {
        let l = Lease {
            budget: 100,
            used_in: AtomicU64::new(0),
            used_out: AtomicU64::new(0),
            expires: Instant::now() + LEASE_TTL,
        };
        meter(
            &l,
            &json!({"type": "message_start", "message": {"usage": {"input_tokens": 10, "cache_read_input_tokens": 5, "output_tokens": 1}}}),
        );
        meter(
            &l,
            &json!({"type": "message_delta", "usage": {"output_tokens": 42}}),
        );
        assert_eq!(l.used_in.load(Ordering::Relaxed), 15);
        assert_eq!(l.used_out.load(Ordering::Relaxed), 42);
        meter(
            &l,
            &json!({"type": "message", "usage": {"input_tokens": 3, "output_tokens": 4}}),
        );
        assert_eq!(l.used_in.load(Ordering::Relaxed), 18);
        assert_eq!(l.used_out.load(Ordering::Relaxed), 46);
    }

    #[tokio::test]
    async fn leases_open_and_close() {
        use skillsarena_runner::agent::Gateway as _;
        let gw = Gateway::new(
            "http://skillsarena:8490".into(),
            "https://api.anthropic.com".into(),
            Some("sk-real".into()),
        );
        let (id, env) = gw.open(1000).await.unwrap();
        assert_eq!(env[0].1, "http://skillsarena:8490/internal/gateway");
        assert!(env[1].1.starts_with("sarun_"));
        assert!(!env.iter().any(|(_, v)| v.contains("sk-real")));
        assert!(gw.lease(&env[1].1).is_some());
        assert_eq!(gw.close(&id).await, (0, 0));
        assert!(gw.lease(&env[1].1).is_none());
        let none = Gateway::new("x".into(), "y".into(), None);
        assert!(none.open(1).await.is_err());
    }
}
