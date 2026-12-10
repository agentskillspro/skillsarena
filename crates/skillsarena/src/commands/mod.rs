pub mod account;
pub mod admin;
pub mod challenge;
pub mod demo;
pub mod install;
pub mod lint;
pub mod publish;
pub mod serve;

use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

/// A SKILL.md path from a file or a folder.
pub fn skill_md_path(path: &Path) -> Result<PathBuf> {
    if path.is_dir() {
        let p = path.join("SKILL.md");
        if p.is_file() {
            return Ok(p);
        }
        bail!("there's no SKILL.md in {}", path.display());
    }
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    bail!("{} doesn't exist", path.display())
}
