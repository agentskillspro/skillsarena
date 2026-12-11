//! `skillsarena login | logout | whoami`

use crate::client::{ASP_DEFAULT, Client, Credentials, Saved, normalize_url};
use crate::ui;
use anyhow::{Result, bail};
use std::process::ExitCode;
use std::time::Duration;

#[derive(clap::Args)]
pub struct LoginArgs {
    /// The arena, e.g. https://arena.acme.internal (default: SKILLSARENA_URL or your last login)
    #[arg(long, env = "SKILLSARENA_URL")]
    url: Option<String>,
    /// Log in to AgentSkillsPro instead (for `publish --to agentskillspro`)
    #[arg(long, conflicts_with = "url")]
    asp: bool,
    /// Save an existing API key instead of logging in through the browser
    #[arg(long)]
    api_key: Option<String>,
}

#[derive(clap::Args)]
pub struct LogoutArgs {
    #[arg(long, env = "SKILLSARENA_URL")]
    url: Option<String>,
    #[arg(long, conflicts_with = "url")]
    asp: bool,
}

fn target(url: Option<String>, asp: bool) -> Result<String> {
    if asp {
        return normalize_url(
            &std::env::var("SKILLSARENA_ASP_URL").unwrap_or_else(|_| ASP_DEFAULT.into()),
        );
    }
    match url.or(Credentials::load()?.default) {
        Some(u) => normalize_url(&u),
        None => bail!(
            "which arena? `skillsarena login --url https://arena.example.com` (or --asp for AgentSkillsPro)"
        ),
    }
}

pub async fn login(a: LoginArgs) -> Result<ExitCode> {
    let base = target(a.url, a.asp)?;
    let mut creds = Credentials::load()?;
    let (token, by_login, workspace) = if let Some(k) = a.api_key {
        (k, false, None)
    } else {
        let anon = Client::new(&base, None)?;
        let start = anon
            .post(
                "/v1/auth/device/start",
                &serde_json::json!({"client": "skillsarena"}),
            )
            .await?;
        let code = start["user_code"].as_str().unwrap_or("");
        let uri = start["verification_uri"].as_str().unwrap_or("");
        let device = start["device_code"].as_str().unwrap_or("").to_string();
        let mut interval = start["interval"].as_u64().unwrap_or(5);
        println!("\nOpen  {}", ui::cyan(uri));
        println!("and enter the code  {}\n", ui::bold(code));
        let deadline = std::time::Instant::now()
            + Duration::from_secs(start["expires_in"].as_u64().unwrap_or(600));
        loop {
            tokio::time::sleep(Duration::from_secs(interval)).await;
            if std::time::Instant::now() > deadline {
                bail!("the code expired; run `skillsarena login` again");
            }
            let (status, body) = anon
                .post_raw(
                    "/v1/auth/device/poll",
                    &serde_json::json!({"device_code": device}),
                )
                .await?;
            match status {
                200 => {
                    break (
                        body["token"].as_str().unwrap_or("").to_string(),
                        true,
                        body["workspace_id"].as_str().map(str::to_string),
                    );
                }
                428 => {}
                429 => interval += 5,
                403 => bail!("the login was denied"),
                410 => bail!("the code expired; run `skillsarena login` again"),
                other => bail!("unexpected answer from {base}: HTTP {other}"),
            }
        }
    };
    if token.is_empty() {
        bail!("the server sent no token");
    }
    let me = Client::new(&base, Some(token.clone()))?
        .get("/v1/auth/session")
        .await?;
    creds.servers.insert(
        base.clone(),
        Saved {
            token,
            created_by_login: by_login,
            workspace_id: workspace.or(me["workspace_id"].as_str().map(str::to_string)),
        },
    );
    if !a.asp {
        creds.default = Some(base.clone());
    }
    creds.save()?;
    let who = me["handle"]
        .as_str()
        .map(|h| format!("@{h}"))
        .or(me["email"].as_str().map(str::to_string))
        .unwrap_or_else(|| "your account".into());
    println!(
        "{} logged in to {} as {}",
        ui::green("✓"),
        base,
        ui::bold(&who)
    );
    Ok(ExitCode::SUCCESS)
}

pub async fn logout(a: LogoutArgs) -> Result<ExitCode> {
    let base = target(a.url, a.asp)?;
    let mut creds = Credentials::load()?;
    let Some(saved) = creds.servers.remove(&base) else {
        println!("not logged in to {base}");
        return Ok(ExitCode::SUCCESS);
    };
    if saved.created_by_login {
        let c = Client::new(&base, Some(saved.token))?;
        // Revoke the key this login created; never someone else's.
        if let Err(e) = revoke_own_key(&c).await {
            eprintln!(
                "{} couldn't revoke the key on the server ({e}); it's removed locally",
                ui::yellow("note:")
            );
        }
    }
    if creds.default.as_deref() == Some(base.as_str()) {
        creds.default = None;
    }
    creds.save()?;
    println!("{} logged out of {base}", ui::green("✓"));
    Ok(ExitCode::SUCCESS)
}

/// Revoke the API key `c` authenticates with. AgentSkillsPro's
/// `POST /v1/auth/logout` only ends browser sessions, so a key is revoked by
/// id (`DELETE /v1/auth/keys/:id`, the id being the session's `session_id`);
/// skillsarena instances support the same route.
async fn revoke_own_key(c: &Client) -> Result<()> {
    let me = c.get("/v1/auth/session").await?;
    match (me["principal"].as_str(), me["session_id"].as_str()) {
        (Some("api_key"), Some(id)) => c.delete(&format!("/v1/auth/keys/{id}")).await,
        _ => c
            .post("/v1/auth/logout", &serde_json::json!({}))
            .await
            .map(|_| ()),
    }
}

pub async fn whoami(url: Option<String>, asp: bool) -> Result<ExitCode> {
    let c = if asp {
        Client::asp()?
    } else {
        Client::instance(url.as_deref())?
    };
    if c.token.is_none() {
        let how = if asp {
            "skillsarena login --asp"
        } else {
            "skillsarena login"
        };
        println!("not logged in to {} (run `{how}`)", c.base);
        return Ok(ExitCode::from(1));
    }
    let me = c.get("/v1/auth/session").await?;
    if asp {
        // AgentSkillsPro has no handles: show the account and workspace.
        println!(
            "{}  {}",
            me["email"].as_str().unwrap_or("(a workspace key)"),
            ui::dim(&format!(
                "{} · workspace {}",
                c.base,
                me["workspace_id"].as_str().unwrap_or("?")
            ))
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "@{}  {}  {}",
        me["handle"].as_str().unwrap_or("?"),
        me["email"].as_str().unwrap_or(""),
        ui::dim(&format!(
            "{} · {}",
            c.base,
            me["role"].as_str().unwrap_or("")
        ))
    );
    Ok(ExitCode::SUCCESS)
}
