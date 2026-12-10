//! `skillsarena serve`

use anyhow::Result;
use skillsarena_server::config::{AuthMode, Config, Source};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(clap::Args)]
pub struct Args {
    /// skillsarena.toml (settings can also be SKILLSARENA_* environment variables)
    #[arg(long, short, env = "SKILLSARENA_CONFIG")]
    config: Option<PathBuf>,
    /// Address to listen on (default 127.0.0.1; 0.0.0.0 in Docker)
    #[arg(long)]
    host: Option<String>,
    /// Port (default 8490)
    #[arg(long, short)]
    port: Option<u16>,
    /// Data folder: database and published skills (default ~/.skillsarena/data)
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Extra challenge packs (repeatable)
    #[arg(long = "challenges", value_name = "DIR")]
    challenges: Vec<PathBuf>,
}

pub async fn run(a: Args) -> Result<ExitCode> {
    let json_logs = std::env::var("SKILLSARENA_LOG_FORMAT").is_ok_and(|v| v == "json");
    let filter = tracing_subscriber::EnvFilter::try_from_env("SKILLSARENA_LOG")
        .unwrap_or_else(|_| "skillsarena=info,skillsarena_server=info,tower_http=warn".into());
    if json_logs {
        tracing_subscriber::fmt()
            .json()
            .with_env_filter(filter)
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .init();
    }

    let mut env: BTreeMap<String, String> = std::env::vars()
        .filter_map(|(k, v)| k.strip_prefix("SKILLSARENA_").map(|k| (k.to_string(), v)))
        .collect();
    if let Some(h) = a.host {
        env.insert("HOST".into(), h);
    }
    if let Some(p) = a.port {
        env.insert("PORT".into(), p.to_string());
    }
    if let Some(d) = a.data_dir {
        env.insert("DATA_DIR".into(), d.display().to_string());
    }
    if !a.challenges.is_empty() {
        let mut dirs: Vec<String> = a
            .challenges
            .iter()
            .map(|d| d.display().to_string())
            .collect();
        if let Some(existing) = env.get("CHALLENGE_DIRS") {
            dirs.push(existing.clone());
        }
        env.insert("CHALLENGE_DIRS".into(), dirs.join(":"));
    }
    let cfg = Config::from_source(&Source::from_parts(a.config.as_deref(), env)?)?;
    let url = cfg.origin();
    let mode = cfg.auth_mode;
    let state = skillsarena_server::state::build(cfg).await?;
    let challenges = state.challenges();
    println!();
    println!(
        "  {}  {}",
        crate::ui::bold("skillsarena"),
        crate::ui::dim(env!("CARGO_PKG_VERSION"))
    );
    println!("  {}  {}", crate::ui::dim("open   "), crate::ui::cyan(&url));
    match mode {
        AuthMode::Solo => println!("  {}  solo (just you, no login)", crate::ui::dim("mode   ")),
        AuthMode::Connected => println!(
            "  {}  connected ({})",
            crate::ui::dim("mode   "),
            state.cfg.providers.join(", ")
        ),
    }
    println!(
        "  {}  {} loaded",
        crate::ui::dim("challenges"),
        challenges.by_id.len()
    );
    match (&state.runners.llm, &state.runners.agent) {
        (None, None) => println!(
            "  {}  {}",
            crate::ui::dim("runner "),
            crate::ui::yellow(
                "none: set SKILLSARENA_LLM=anthropic/claude-opus-5-5 (or a local model) to play"
            )
        ),
        (llm, agent) => {
            if let Some(l) = llm {
                println!("  {}  {}", crate::ui::dim("runner "), l.profile());
            }
            if let Some(g) = agent {
                println!("  {}  {}", crate::ui::dim("agent  "), g.profile());
            }
        }
    }
    println!();
    skillsarena_server::serve(state).await?;
    Ok(ExitCode::SUCCESS)
}
