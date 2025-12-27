mod config;
mod db;
mod error;
mod handlers;
mod llm;
mod models;
mod services;
mod ws;

use axum::{
    routing::{get, post},
    Router,
};
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use crate::config::Config;
use crate::db::Database;
use crate::llm::create_llm_provider;
use crate::ws::{SharedWsState, WsState};

pub struct AppState {
    pub db: Database,
    pub config: Config,
    pub llm: Arc<dyn llm::LlmProvider>,
    pub ws: SharedWsState,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "prompt_arena=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Load configuration
    dotenvy::dotenv().ok();
    let config = Config::from_env()?;

    tracing::info!("Starting Prompt Arena server");

    // Initialize database
    let db = Database::connect(&config.database_url).await?;
    db.run_migrations().await?;

    // Initialize LLM provider
    let llm = create_llm_provider(&config)?;

    // Initialize WebSocket state
    let ws_state: SharedWsState = Arc::new(WsState::new());

    // Create app state
    let state = Arc::new(AppState {
        db,
        config: config.clone(),
        llm,
        ws: ws_state,
    });

    // Build router
    let app = Router::new()
        .route("/health", get(|| async { "OK" }))
        // Auth routes
        .route("/api/auth/register", post(handlers::auth::register))
        .route("/api/auth/login", post(handlers::auth::login))
        .route("/api/auth/me", get(handlers::auth::me))
        // Daily Brief routes
        .route("/api/daily", get(handlers::daily::get_daily_challenge))
        .route("/api/daily/submit", post(handlers::daily::submit))
        .route("/api/daily/leaderboard", get(handlers::daily::leaderboard))
        // Player routes
        .route("/api/players/:id/stats", get(handlers::player::get_stats))
        // Token Gauntlet routes
        .route("/api/gauntlet/status", get(handlers::gauntlet::get_status))
        .route("/api/gauntlet/submit", post(handlers::gauntlet::submit))
        .route("/api/gauntlet/leaderboard", get(handlers::gauntlet::leaderboard))
        .route("/api/gauntlet/history", get(handlers::gauntlet::history))
        // Blitz Reveal WebSocket
        .route("/api/blitz/ws", get(ws::blitz::ws_handler))
        // Adaptive Coach routes
        .route("/api/coach/profile", get(handlers::coach::get_profile))
        .route("/api/coach/session", get(handlers::coach::get_session))
        .route("/api/coach/start", post(handlers::coach::start_session))
        .route("/api/coach/hint", post(handlers::coach::get_hint))
        .route("/api/coach/submit", post(handlers::coach::submit_attempt))
        .route("/api/coach/next", get(handlers::coach::next_puzzle))
        .route("/api/coach/end", post(handlers::coach::end_session))
        // Puzzle generation routes
        .route("/api/puzzles/generate", post(handlers::puzzles::generate_puzzle))
        .route("/api/puzzles/generate-batch", post(handlers::puzzles::generate_batch))
        .route("/api/puzzles/:id/test", post(handlers::puzzles::test_puzzle))
        .route("/api/puzzles/pool-status", get(handlers::puzzles::pool_status))
        .route("/api/puzzles/save", post(handlers::puzzles::save_generated_puzzle))
        .layer(CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    // Start server
    let addr = format!("{}:{}", config.server_host, config.server_port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("Listening on {}", addr);

    axum::serve(listener, app).await?;

    Ok(())
}
