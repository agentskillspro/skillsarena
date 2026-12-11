//! # skillsarena-server
//!
//! The arena your company runs for itself: challenges and leaderboards for
//! agent skills, accounts for everyone (company SSO or AgentSkillsPro), and a
//! catalogue where people publish skills under their own name.
//!
//! [`app`] builds the router; [`serve`] runs it. Everything is in one binary
//! with SQLite by default, so `skillsarena serve` is the whole install.

#![forbid(unsafe_code)]

pub mod api;
pub mod auth;
pub mod budget;
pub mod challenges;
pub mod config;
pub mod db;

/// Files compiled into the binary by `build.rs`: the built-in challenge pack
/// and, when it was built, the web app.
pub mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded.rs"));
}

pub mod error;
pub mod gateway;
pub mod jobs;
pub mod live;
pub mod modes;
pub mod ratings;
pub mod showdown;
pub mod state;
pub mod storage;
pub mod ui;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use state::AppState;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

/// Largest request body (skill bundles are capped at 10 MiB).
const BODY_LIMIT: usize = 12 * 1024 * 1024;

async fn healthz() -> &'static str {
    "ok"
}

async fn readyz(State(state): State<AppState>) -> (StatusCode, Json<serde_json::Value>) {
    match sqlx::query_scalar::<_, i64>("SELECT 1")
        .fetch_one(&state.db)
        .await
    {
        Ok(_) => (StatusCode::OK, Json(serde_json::json!({"status": "ready"}))),
        Err(e) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"status": "database unavailable", "error": e.to_string()})),
        ),
    }
}

/// The whole HTTP app.
pub fn app(state: AppState) -> Router {
    Router::new()
        .merge(api::router())
        .route("/internal/gateway/*path", post(gateway::proxy))
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .fallback(ui::serve)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::middleware,
        ))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Start background work (run queue, live matchmaking) and serve until
/// Ctrl-C / SIGTERM.
pub async fn serve(state: AppState) -> anyhow::Result<()> {
    jobs::start(state.clone()).await?;
    live::spawn(state.clone());
    let addr: std::net::SocketAddr = format!("{}:{}", state.cfg.host, state.cfg.port).parse()?;
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| anyhow::anyhow!("can't listen on {addr}: {e}"))?;
    tracing::info!(%addr, url = %state.cfg.origin(), mode = ?state.cfg.auth_mode, "skillsarena is up");
    if state.cfg.auth_mode == config::AuthMode::Solo && !addr.ip().is_loopback() {
        tracing::warn!(
            "solo mode has no login and is listening on {addr}: anyone who can reach this port is the admin. \
             Publish the port on localhost only (docker run -p 127.0.0.1:8490:8490 …) or use SKILLSARENA_AUTH_MODE=connected"
        );
    }
    axum::serve(
        listener,
        app(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let ctrl_c = tokio::signal::ctrl_c();
        #[cfg(unix)]
        {
            let mut term =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    .expect("signal handler");
            tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
        }
        #[cfg(not(unix))]
        let _ = ctrl_c.await;
    })
    .await?;
    Ok(())
}
