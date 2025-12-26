mod config;
mod db;
mod error;
mod handlers;
mod llm;
mod models;
mod services;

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

pub struct AppState {
    pub db: Database,
    pub config: Config,
    pub llm: Arc<dyn llm::LlmProvider>,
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

    // Create app state
    let state = Arc::new(AppState { db, config: config.clone(), llm });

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
