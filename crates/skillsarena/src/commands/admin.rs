//! `skillsarena admin …`: direct database access for operators (break-glass
//! keys for CI, promoting the first admin). Reads the same config as `serve`.

use crate::ui;
use anyhow::{Result, bail};
use skillsarena_server::config::{Config, Source};
use skillsarena_server::db;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// Mint an API key for a user (prints it once)
    CreateKey {
        /// The user's email or @handle
        user: String,
        #[arg(long, default_value = "admin-cli")]
        name: String,
        #[arg(long, short, env = "SKILLSARENA_CONFIG")]
        config: Option<PathBuf>,
    },
    /// Fill a data folder with a demo arena (offline fake model; for screenshots and trying the UI)
    Demo(super::demo::Args),
    /// Make a user an admin
    Promote {
        /// The user's email or @handle
        user: String,
        #[arg(long, short, env = "SKILLSARENA_CONFIG")]
        config: Option<PathBuf>,
    },
}

async fn pool(config: Option<PathBuf>) -> Result<db::Pool> {
    let cfg = Config::from_source(&Source::load(config.as_deref())?)?;
    db::connect(&cfg.database_url).await
}

async fn find(pool: &db::Pool, user: &str) -> Result<(String, String)> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT id, handle FROM users WHERE email = $1 OR handle = $2")
            .bind(user.to_ascii_lowercase())
            .bind(user.trim_start_matches('@'))
            .fetch_optional(pool)
            .await?;
    match row {
        Some(r) => Ok(r),
        None => bail!("no user `{user}` (people appear after their first sign-in)"),
    }
}

pub async fn run(cmd: Cmd) -> Result<ExitCode> {
    match cmd {
        Cmd::Demo(a) => return super::demo::run(a).await,
        Cmd::CreateKey { user, name, config } => {
            let pool = pool(config).await?;
            let (id, handle) = find(&pool, &user).await?;
            let token = db::secret("sak");
            sqlx::query("INSERT INTO api_keys (id, user_id, name, token_hash, created_at) VALUES ($1, $2, $3, $4, $5)")
                .bind(db::id("key"))
                .bind(&id)
                .bind(&name)
                .bind(db::hash_secret(&token))
                .bind(db::now())
                .execute(&pool)
                .await?;
            db::audit(
                &pool,
                None,
                "admin_cli.api_key_created",
                Some(&id),
                Some(&name),
            )
            .await;
            eprintln!("{} key for @{handle} (shown once):", ui::green("✓"));
            println!("{token}");
        }
        Cmd::Promote { user, config } => {
            let pool = pool(config).await?;
            let (id, handle) = find(&pool, &user).await?;
            sqlx::query("UPDATE users SET role = 'admin' WHERE id = $1")
                .bind(&id)
                .execute(&pool)
                .await?;
            db::audit(&pool, None, "admin_cli.promoted", Some(&id), None).await;
            println!("{} @{handle} is now an admin", ui::green("✓"));
        }
    }
    Ok(ExitCode::SUCCESS)
}
