//! `skillsarena install @handle/name[@version]`

use crate::client::Client;
use crate::ui;
use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(clap::Args)]
pub struct Args {
    /// @handle/skill-name, optionally @version
    skill: String,
    #[arg(long, env = "SKILLSARENA_URL")]
    url: Option<String>,
    /// Where skills go (default .claude/skills in this project; --user for ~/.claude/skills)
    #[arg(long)]
    dir: Option<PathBuf>,
    /// Install for your user rather than this project
    #[arg(long)]
    user: bool,
    /// Replace an existing folder
    #[arg(long)]
    force: bool,
}

pub async fn run(a: Args) -> Result<ExitCode> {
    let (reference, version) = match a.skill.rsplit_once('@') {
        Some((r, v)) if !r.is_empty() && r.contains('/') => (r.to_string(), v.to_string()),
        _ => (a.skill.clone(), "latest".into()),
    };
    let r =
        skillsarena_core::name::SkillRef::parse(&reference).map_err(|e| anyhow::anyhow!("{e}"))?;
    let c = Client::instance(a.url.as_deref())?;
    let (bytes, headers) = c
        .get_bytes(&format!(
            "/v1/skills/{}/{}/versions/{version}/bundle",
            r.handle, r.name
        ))
        .await?;
    if let Some(want) = headers
        .get("x-skillsarena-sha256")
        .and_then(|v| v.to_str().ok())
    {
        let got = skillsarena_core::sha256_hex(&bytes);
        if got != want {
            bail!("the download is corrupt (sha256 {got}, expected {want})");
        }
    }
    let b = skillsarena_core::bundle::unpack(&bytes, true).map_err(|e| anyhow::anyhow!("{e}"))?;
    let root = match (a.dir, a.user) {
        (Some(d), _) => d,
        (None, true) => {
            PathBuf::from(std::env::var_os("HOME").context("no HOME")?).join(".claude/skills")
        }
        (None, false) => PathBuf::from(".claude/skills"),
    };
    let target = root.join(&r.name);
    if target.exists() && !a.force {
        bail!("{} exists; pass --force to replace it", target.display());
    }
    // Unpack beside the target, then swap, so a failure never leaves half a skill.
    std::fs::create_dir_all(&root)?;
    let staging = root.join(format!(".{}.installing", r.name));
    let _ = std::fs::remove_dir_all(&staging);
    for (path, data) in b.all_files() {
        let p = staging.join(&path);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(p, data)?;
    }
    if target.exists() {
        std::fs::remove_dir_all(&target)?;
    }
    std::fs::rename(&staging, &target)?;
    let v = headers
        .get("x-skillsarena-version")
        .and_then(|v| v.to_str().ok())
        .unwrap_or(&version)
        .to_string();
    println!(
        "{} installed {} {} → {}",
        ui::green("✓"),
        ui::bold(&r.to_string()),
        v,
        target.display()
    );
    Ok(ExitCode::SUCCESS)
}
