//! The loaded challenges: the built-in `core` pack (compiled into the binary)
//! plus every pack in `SKILLSARENA_CHALLENGE_DIRS`. Invalid challenges are
//! reported to admins and skipped; they never stop the server.

use crate::db::{self, Pool};
use rust_embed::RustEmbed;
use serde::Serialize;
use skillsarena_core::challenge::{self, Challenge, Mode, ValidationReport};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(RustEmbed)]
#[folder = "../../packs/core"]
struct CorePack;

/// Everything loaded, with problems.
#[derive(Debug, Default)]
pub struct Challenges {
    pub by_id: BTreeMap<String, Challenge>,
    pub reports: BTreeMap<String, ValidationReport>,
    pub load_errors: Vec<LoadProblem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadProblem {
    pub pack: String,
    pub challenge: String,
    pub error: String,
}

impl Challenges {
    /// Load from the binary and the configured folders. Each folder in
    /// `dirs` is either a pack (has challenge folders) or a folder of packs.
    pub fn load(dirs: &[PathBuf], builtin: bool) -> Self {
        let mut packs = Vec::new();
        if builtin {
            let files = CorePack::iter()
                .filter_map(|p| CorePack::get(&p).map(|f| (p.to_string(), f.data.into_owned())));
            packs.push(challenge::load_pack_files("core", files));
        }
        for dir in dirs {
            let Ok(rd) = std::fs::read_dir(dir) else {
                packs.push(challenge::Pack {
                    name: dir.display().to_string(),
                    errors: vec![(String::new(), format!("can't read {}", dir.display()))],
                    ..Default::default()
                });
                continue;
            };
            // A folder containing */CHALLENGE.md is a pack; otherwise each
            // subfolder is a pack.
            let subdirs: Vec<PathBuf> = rd
                .flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.path())
                .collect();
            let is_pack = subdirs.iter().any(|d| d.join("CHALLENGE.md").is_file());
            let pack_dirs = if is_pack { vec![dir.clone()] } else { subdirs };
            for p in pack_dirs {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "pack".into());
                match challenge::load_pack_dir(&name, &p) {
                    Ok(pack) => packs.push(pack),
                    Err(e) => packs.push(challenge::Pack {
                        name,
                        errors: vec![(String::new(), e.to_string())],
                        ..Default::default()
                    }),
                }
            }
        }

        let mut out = Self::default();
        for pack in packs {
            for (c, e) in pack.errors {
                out.load_errors.push(LoadProblem {
                    pack: pack.name.clone(),
                    challenge: c,
                    error: e,
                });
            }
            for c in pack.challenges {
                let report = challenge::validate(&c);
                let id = c.global_id();
                if out.by_id.contains_key(&id) {
                    out.load_errors.push(LoadProblem {
                        pack: pack.name.clone(),
                        challenge: c.spec.id.clone(),
                        error: format!("{id} is defined twice; keeping the first"),
                    });
                    continue;
                }
                if report.ok() {
                    out.by_id.insert(id.clone(), c);
                } else {
                    tracing::warn!(challenge = %id, problems = report.errors.len(), "challenge has errors; not serving it");
                }
                out.reports.insert(id, report);
            }
        }
        for p in &out.load_errors {
            tracing::warn!(pack = %p.pack, challenge = %p.challenge, error = %p.error, "couldn't load challenge");
        }
        out
    }

    pub fn get(&self, id: &str) -> Option<&Challenge> {
        self.by_id.get(id)
    }

    /// Challenges available in a mode.
    pub fn in_mode(&self, mode: Mode) -> impl Iterator<Item = &Challenge> {
        self.by_id
            .values()
            .filter(move |c| c.spec.modes.contains(&mode))
    }

    /// Mirror what's loaded into the database (for joins and history).
    pub async fn sync(&self, pool: &Pool) -> anyhow::Result<()> {
        let now = db::now();
        sqlx::query("UPDATE challenges SET active = 0")
            .execute(pool)
            .await?;
        for c in self.by_id.values() {
            sqlx::query(
                "INSERT INTO challenges (id, pack, version, content_hash, title, difficulty, competencies, modes, needs_agent, active, loaded_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 1, $10)
                 ON CONFLICT (id) DO UPDATE SET pack = $2, version = $3, content_hash = $4, title = $5, difficulty = $6,
                   competencies = $7, modes = $8, needs_agent = $9, active = 1, loaded_at = $10",
            )
            .bind(c.global_id())
            .bind(&c.pack)
            .bind(c.spec.version as i64)
            .bind(&c.content_hash)
            .bind(&c.spec.title)
            .bind(c.spec.difficulty as i64)
            .bind(serde_json::to_string(&c.spec.competencies)?)
            .bind(serde_json::to_string(&c.spec.modes)?)
            .bind(c.needs_agent() as i64)
            .bind(&now)
            .execute(pool)
            .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_builtin_pack() {
        let c = Challenges::load(&[], true);
        assert!(c.load_errors.is_empty(), "{:?}", c.load_errors);
        assert!(c.by_id.len() >= 10);
        assert!(c.get("core/csv-dates").is_some());
        assert!(c.in_mode(Mode::Showdown).count() >= 10);
    }

    #[test]
    fn enterprise_dirs_and_broken_challenges() {
        let dir = tempfile::tempdir().unwrap();
        let pack = dir.path().join("acme");
        std::fs::create_dir_all(pack.join("good")).unwrap();
        std::fs::create_dir_all(pack.join("broken")).unwrap();
        std::fs::write(pack.join("good/CHALLENGE.md"), "---\nid: good\ntitle: Good\ndifficulty: 1\ncompetencies: [x]\ntasks:\n  - id: t\n    prompt: hi\n    graders:\n      - type: contains\n        value: hi\n---\nBrief\n").unwrap();
        std::fs::write(
            pack.join("broken/CHALLENGE.md"),
            "---\nid: broken\ntitle: B\ndifficulty: 9\ntasks: []\n---\n",
        )
        .unwrap();
        let c = Challenges::load(&[dir.path().to_path_buf()], false);
        assert!(c.get("acme/good").is_some());
        assert!(c.get("acme/broken").is_none());
        assert!(!c.reports["acme/broken"].ok());
    }
}
