//! Shared server state.

use crate::auth::RateLimiter;
use crate::auth::oidc::Oidc;
use crate::challenges::Challenges;
use crate::config::{AuthMode, Config};
use crate::db::{self, Pool};
use crate::gateway::Gateway;
use crate::jobs::{Jobs, RunEvent};
use crate::live::LiveHub;
use crate::storage::{BlobStore, FsStore};
use skillsarena_runner::agent::{AgentCliRunner, Credentials};
use skillsarena_runner::llm::{LlmClient, ModelSpec};
use skillsarena_runner::sandbox::Sandbox;
use skillsarena_runner::{Judge, LlmApiRunner, Runners};
use std::sync::{Arc, RwLock};

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub db: Pool,
    pub challenges: Arc<RwLock<Arc<Challenges>>>,
    pub runners: Runners,
    /// Why a runner isn't available (shown to admins), if it isn't.
    pub runner_notes: Arc<Vec<String>>,
    pub jobs: Jobs,
    pub events: tokio::sync::broadcast::Sender<RunEvent>,
    pub live: Arc<LiveHub>,
    pub gateway: Option<Arc<Gateway>>,
    pub storage: Arc<dyn BlobStore>,
    pub http: reqwest::Client,
    pub oidc: Arc<Oidc>,
    pub limiter: Arc<RateLimiter>,
    pub solo_user_id: Option<String>,
}

impl AppState {
    /// The current challenge set (a snapshot; reloads swap it atomically).
    pub fn challenges(&self) -> Arc<Challenges> {
        self.challenges.read().expect("challenges lock").clone()
    }

    /// Reload challenge packs from disk.
    pub async fn reload_challenges(&self) -> anyhow::Result<Arc<Challenges>> {
        let c = Arc::new(Challenges::load(
            &self.cfg.challenge_dirs,
            !self.cfg.disable_builtin_challenges,
        ));
        c.sync(&self.db).await?;
        *self.challenges.write().expect("challenges lock") = c.clone();
        Ok(c)
    }
}

/// Build the runners from config. Missing keys don't stop the server: they
/// become notes, and play endpoints answer 503 with the reason.
pub fn build_runners(cfg: &Config, gateway: Option<Arc<Gateway>>) -> (Runners, Vec<String>) {
    let mut notes = Vec::new();
    let mut runners = Runners::default();
    let build =
        |spec: &ModelSpec, what: &str, notes: &mut Vec<String>| -> Option<Arc<dyn LlmClient>> {
            match spec.build() {
                Ok(c) => Some(c),
                Err(e) => {
                    notes.push(format!("{what}: {e}"));
                    None
                }
            }
        };
    let model = cfg.llm.as_ref().and_then(|s| build(s, "model", &mut notes));
    if cfg.llm.is_none() {
        notes.push("no model is configured: set SKILLSARENA_LLM (e.g. anthropic/claude-opus-5-5, or openai-compatible/<model> with SKILLSARENA_LLM_BASE_URL)".into());
    }
    let judge = match &cfg.judge {
        Some(s) => build(s, "judge", &mut notes),
        None => model.clone(),
    };
    runners.llm = model.clone().map(|m| Arc::new(LlmApiRunner::new(m)) as _);
    runners.judge = judge.clone().map(|j| Arc::new(Judge::new(j)));
    runners.router = judge.or(model);

    if cfg.agent.enabled {
        let credentials = match (&cfg.agent.sandbox, gateway) {
            (_, Some(g)) => Credentials::Gateway(g),
            (Sandbox::None, None) => {
                // Unsandboxed (solo/opt-in): pass the key straight through.
                let env: Vec<(String, String)> = ["ANTHROPIC_API_KEY", "ANTHROPIC_BASE_URL"]
                    .iter()
                    .filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v)))
                    .collect();
                Credentials::Passthrough(env)
            }
            (_, None) => {
                notes.push("agent runner: the model gateway is off (no ANTHROPIC_API_KEY)".into());
                Credentials::Passthrough(vec![])
            }
        };
        let secrets: Vec<String> = ["ANTHROPIC_API_KEY", "OPENAI_API_KEY"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .collect();
        runners.agent = Some(Arc::new(AgentCliRunner {
            sandbox: cfg.agent.sandbox.clone(),
            credentials,
            model: cfg.agent.model.clone(),
            secrets,
        }));
    }
    (runners, notes)
}

/// Everything a running server needs.
pub async fn build(cfg: Config) -> anyhow::Result<AppState> {
    let pool = db::connect(&cfg.database_url).await?;
    build_with_pool(cfg, pool, None).await
}

/// Build with a given pool and (for tests) given runners.
pub async fn build_with_pool(
    cfg: Config,
    pool: Pool,
    runners_override: Option<Runners>,
) -> anyhow::Result<AppState> {
    let solo_user_id = match cfg.auth_mode {
        AuthMode::Solo => Some(crate::auth::ensure_solo_user(&pool).await?),
        AuthMode::Connected => None,
    };
    let gateway = if cfg.agent.enabled && cfg.agent.sandbox != Sandbox::None {
        let key = std::env::var("ANTHROPIC_API_KEY").ok();
        let upstream = std::env::var("ANTHROPIC_BASE_URL")
            .unwrap_or_else(|_| "https://api.anthropic.com".into());
        let public = cfg
            .agent
            .gateway_url
            .clone()
            .unwrap_or_else(|| match &cfg.agent.sandbox {
                Sandbox::Docker(_) => format!("http://skillsarena:{}", cfg.port),
                _ => format!("http://127.0.0.1:{}", cfg.port),
            });
        Some(Arc::new(Gateway::new(public, upstream, key)))
    } else {
        None
    };
    let (runners, notes) = match runners_override {
        Some(r) => (r, vec![]),
        None => build_runners(&cfg, gateway.clone()),
    };
    for n in &notes {
        tracing::warn!("{n}");
    }
    let storage = Arc::new(FsStore::new(cfg.storage_dir.clone())?);
    let (events, _) = tokio::sync::broadcast::channel(256);
    let cfg = Arc::new(cfg);
    let jobs = Jobs::new();
    let state = AppState {
        challenges: Arc::new(RwLock::new(Arc::new(Challenges::default()))),
        live: Arc::new(LiveHub::default()),
        cfg,
        db: pool,
        runners,
        runner_notes: Arc::new(notes),
        jobs,
        events,
        gateway,
        storage,
        http: reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
            .user_agent(concat!("skillsarena/", env!("CARGO_PKG_VERSION")))
            .build()?,
        oidc: Arc::new(Oidc::default()),
        limiter: Arc::new(RateLimiter::default()),
        solo_user_id,
    };
    state.reload_challenges().await?;
    crate::showdown::seed_suites(&state).await?;
    Ok(state)
}
