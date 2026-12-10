//! `skillsarena lint`

use crate::ui;
use anyhow::Result;
use std::path::PathBuf;
use std::process::ExitCode;

pub fn run(path: PathBuf, challenge: Option<String>, json: bool) -> Result<ExitCode> {
    let md_path = super::skill_md_path(&path)?;
    let dir = md_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let mut files = skillsarena_core::bundle::read_dir(&dir).unwrap_or_default();
    files.remove("SKILL.md");
    let check = skillsarena_core::skill::check(&std::fs::read_to_string(&md_path)?, &files);
    let gate = match &challenge {
        Some(id) => {
            let all = skillsarena_server::challenges::Challenges::load(&[], true);
            let c = all
                .get(id)
                .or_else(|| all.get(&format!("core/{id}")))
                .ok_or_else(|| anyhow::anyhow!("no challenge `{id}`"))?;
            Some(skillsarena_core::scoring::gate(&c.spec, &check))
        }
        None => None,
    };
    if json {
        let mut v = serde_json::to_value(&check)?;
        if let Some(g) = &gate {
            v["gate"] = serde_json::json!(g.as_ref().err());
        }
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        let mark = if check.valid {
            ui::green("✓")
        } else {
            ui::red("✗")
        };
        println!(
            "{mark} {}  {} tokens · quality {}/100",
            ui::bold(if check.name.is_empty() {
                "(unnamed)"
            } else {
                &check.name
            }),
            check.skill_tokens,
            check.quality
        );
        for e in &check.errors {
            println!("  {} [{}] {}", ui::red("error"), e.code, e.message);
        }
        for w in &check.warnings {
            println!("  {} [{}] {}", ui::yellow("warn "), w.code, w.message);
        }
        match &gate {
            Some(Ok(())) => println!(
                "  {} fits {}",
                ui::green("✓"),
                challenge.unwrap_or_default()
            ),
            Some(Err(e)) => println!("  {} {e}", ui::red("✗")),
            None => {}
        }
    }
    let ok = check.valid && gate.as_ref().is_none_or(|g| g.is_ok());
    Ok(if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
