//! `skillsarena publish`: under your account on the arena, or to the
//! AgentSkillsPro marketplace (`--to agentskillspro`, the same flow as
//! `pruf publish`).

use crate::client::{Client, HttpError};
use crate::ui;
use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(clap::Args)]
pub struct Args {
    /// A skill folder (with SKILL.md) or a SKILL.md
    #[arg(default_value = ".")]
    path: PathBuf,
    #[arg(long, env = "SKILLSARENA_URL")]
    url: Option<String>,
    /// Version (default: the frontmatter's, else the next patch)
    #[arg(long)]
    version: Option<String>,
    /// Only you (and admins) can see it
    #[arg(long)]
    private: bool,
    /// Enter Showdown suites (comma-separated suite ids)
    #[arg(long, value_delimiter = ',')]
    showdown: Vec<String>,
    /// Publish files that look like secrets (.env, keys) anyway
    #[arg(long)]
    include_sensitive_files: bool,
    /// `agentskillspro` publishes to the public marketplace instead
    #[arg(long)]
    to: Option<String>,
    /// Marketplace slug (default: the skill name)
    #[arg(long)]
    slug: Option<String>,
    /// Marketplace vertical
    #[arg(long, default_value = "general")]
    vertical: String,
    /// Marketplace category
    #[arg(long, default_value = "general")]
    category: String,
    #[arg(long)]
    json: bool,
}

pub async fn run(a: Args) -> Result<ExitCode> {
    let md = super::skill_md_path(&a.path)?;
    let dir = md
        .parent()
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));
    let files = skillsarena_core::bundle::read_dir(&dir)?;
    let skill_md = String::from_utf8(files.get("SKILL.md").cloned().unwrap_or_default())
        .context("SKILL.md isn't UTF-8")?;
    let mut others = files.clone();
    others.remove("SKILL.md");
    let check = skillsarena_core::skill::check(&skill_md, &others);
    if !check.valid {
        for e in &check.errors {
            eprintln!("  {} [{}] {}", ui::red("error"), e.code, e.message);
        }
        bail!(
            "fix the errors above first (skillsarena lint {})",
            a.path.display()
        );
    }
    let bundle = skillsarena_core::bundle::pack_files(&files, a.include_sensitive_files)
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    match a.to.as_deref() {
        None | Some("arena") => to_arena(&a, bundle).await,
        Some("agentskillspro") | Some("asp") => to_asp(&a, &check, bundle).await,
        Some(other) => {
            bail!("--to {other}: use agentskillspro (or leave it out to publish to your arena)")
        }
    }
}

async fn to_arena(a: &Args, bundle: Vec<u8>) -> Result<ExitCode> {
    let c = Client::instance(a.url.as_deref())?;
    if c.token.is_none() && !c.base.contains("localhost") && !c.base.contains("127.0.0.1") {
        bail!("log in first: skillsarena login --url {}", c.base);
    }
    let mut q = vec![];
    if let Some(v) = &a.version {
        q.push(format!("version={v}"));
    }
    if a.private {
        q.push("visibility=private".into());
    }
    if !a.showdown.is_empty() {
        q.push(format!("showdown={}", a.showdown.join(",")));
    }
    if a.include_sensitive_files {
        q.push("include_sensitive_files=true".into());
    }
    let path = if q.is_empty() {
        "/v1/skills".to_string()
    } else {
        format!("/v1/skills?{}", q.join("&"))
    };
    let r = c.post_bytes(&path, "application/zstd", bundle).await?;
    if a.json {
        println!("{}", serde_json::to_string_pretty(&r)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "{} published {} {}  {}",
        ui::green("✓"),
        ui::bold(r["ref"].as_str().unwrap_or("")),
        r["version"].as_str().unwrap_or(""),
        ui::dim(&format!(
            "quality {}/100 · {} tokens",
            r["quality"], r["skill_tokens"]
        ))
    );
    println!("  {}", ui::cyan(r["url"].as_str().unwrap_or("")));
    for s in r["showdown"].as_array().into_iter().flatten() {
        match s["error"].as_str() {
            Some(e) => println!(
                "  {} showdown {}: {e}",
                ui::yellow("!"),
                s["suite"].as_str().unwrap_or("")
            ),
            None => println!(
                "  {} entered Showdown {} ({} challenge(s) queued)",
                ui::magenta("⚔"),
                ui::bold(s["suite"].as_str().unwrap_or("")),
                s["challenges"]
            ),
        }
    }
    println!(
        "  colleagues install it with: {}",
        ui::cyan(&format!(
            "skillsarena install {}",
            r["ref"].as_str().unwrap_or("")
        ))
    );
    Ok(ExitCode::SUCCESS)
}

async fn to_asp(
    a: &Args,
    check: &skillsarena_core::SkillCheck,
    bundle: Vec<u8>,
) -> Result<ExitCode> {
    let c = Client::asp()?;
    if c.token.is_none() {
        bail!(
            "publishing to AgentSkillsPro needs an account: run `skillsarena login --asp` (an existing `pruf login` works too)"
        );
    }
    c.require("publish").await?;
    let slug = a.slug.clone().unwrap_or_else(|| check.name.clone());
    let version = a
        .version
        .clone()
        .or(check.version.clone())
        .unwrap_or_else(|| "1.0.0".into());
    let listing = serde_json::json!({
        "slug": slug, "name": check.name, "description": check.description,
        "vertical": a.vertical, "category": a.category, "price_cents": 0, "version": version, "private": a.private,
    });
    // An existing listing is fine if it's ours (an earlier publish may have
    // stopped before the upload); the owner-only upload route tells us.
    let resumed = match c.post("/v1/marketplace/listings", &listing).await {
        Ok(_) => false,
        Err(e)
            if e.downcast_ref::<HttpError>()
                .is_some_and(|h| h.status == 409) =>
        {
            true
        }
        Err(e) => return Err(e),
    };
    let upload = match c
        .post(
            &format!("/v1/marketplace/listings/{slug}/bundle"),
            &serde_json::json!({}),
        )
        .await
    {
        Ok(u) => u,
        Err(e)
            if resumed
                && e.downcast_ref::<HttpError>()
                    .is_some_and(|h| matches!(h.status, 403 | 404)) =>
        {
            bail!(
                "`{slug}` is already taken on AgentSkillsPro (slugs are global); pass --slug <another-name>"
            )
        }
        Err(e) => return Err(e),
    };
    if let Some(max) = upload["max_bytes"].as_u64() {
        anyhow::ensure!(
            bundle.len() as u64 <= max,
            "the bundle exceeds the marketplace's {max}-byte limit"
        );
    }
    c.put_presigned(
        upload["upload_url"].as_str().context("no upload URL")?,
        bundle,
    )
    .await?;
    let done = c
        .post(
            &format!("/v1/marketplace/listings/{slug}/bundle/confirm"),
            &serde_json::json!({}),
        )
        .await?;
    if a.json {
        println!("{}", serde_json::to_string_pretty(&done)?);
    } else {
        println!(
            "{} published {} {} to AgentSkillsPro",
            ui::green("✓"),
            ui::bold(&slug),
            done["version"].as_str().unwrap_or(&version)
        );
        println!(
            "  {}",
            ui::cyan(&format!("https://www.agentskillspro.com/skills/{slug}"))
        );
    }
    Ok(ExitCode::SUCCESS)
}
