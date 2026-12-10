//! Challenges and challenge packs.
//!
//! A pack is a folder of challenge folders:
//!
//! ```text
//! packs/acme/
//!   csv-dates/
//!     CHALLENGE.md          # YAML frontmatter (the spec) + the brief players read
//!     starter/SKILL.md      # optional starting point
//!     fixtures/data.csv     # files tasks reference
//! ```
//!
//! The same loader reads packs from disk and from the binary (the built-in
//! `core` pack), via [`load_pack_files`].

mod spec;
mod validate;

pub use spec::*;
pub use validate::{Problem, ValidationReport, validate};

use std::collections::BTreeMap;
use std::path::Path;

/// Biggest file a challenge may ship (fixtures are inlined into LLM messages).
pub const MAX_CHALLENGE_FILE_BYTES: usize = 512 * 1024;

/// A loaded challenge: spec, brief and every file in its folder.
#[derive(Debug, Clone)]
pub struct Challenge {
    pub pack: String,
    pub spec: ChallengeSpec,
    /// The Markdown body of `CHALLENGE.md`, shown to players.
    pub brief: String,
    /// Every file in the challenge folder except `CHALLENGE.md`, keyed by path
    /// relative to the folder (`/`-separated).
    pub files: BTreeMap<String, Vec<u8>>,
    /// SHA-256 over `CHALLENGE.md` and every file: changes whenever anything
    /// that affects grading changes.
    pub content_hash: String,
}

impl Challenge {
    /// `<pack>/<id>`.
    pub fn global_id(&self) -> String {
        format!("{}/{}", self.pack, self.spec.id)
    }

    /// The starter SKILL.md text, if the challenge has one.
    pub fn starter_skill(&self) -> Option<String> {
        let path = self.spec.starter.as_ref()?;
        let bytes = self.files.get(&resolve_skill_path(path, &self.files)?)?;
        String::from_utf8(bytes.clone()).ok()
    }

    /// Text of a file the challenge references.
    pub fn file_text(&self, path: &str) -> Option<String> {
        self.files
            .get(&normalize(path))
            .and_then(|b| String::from_utf8(b.clone()).ok())
    }

    /// The SKILL.md texts of the routing distractors.
    pub fn distractor_skills(&self) -> Vec<(String, String)> {
        let Some(r) = &self.spec.routing else {
            return vec![];
        };
        r.distractors
            .iter()
            .filter_map(|d| {
                let p = resolve_skill_path(d, &self.files)?;
                Some((
                    d.clone(),
                    String::from_utf8(self.files.get(&p)?.clone()).ok()?,
                ))
            })
            .collect()
    }

    /// Does this challenge need the agent runner (it has `command` graders or
    /// asks for it)?
    pub fn needs_agent(&self) -> bool {
        self.spec.runner.prefer == RunnerKind::Agent
            || self
                .spec
                .tasks
                .iter()
                .flat_map(|t| &t.graders)
                .any(|g| g.kind == GraderType::Command)
    }
}

/// `starter` or `starter/` or `starter/SKILL.md` → the SKILL.md key.
fn resolve_skill_path(path: &str, files: &BTreeMap<String, Vec<u8>>) -> Option<String> {
    let p = normalize(path);
    if files.contains_key(&p) && p.ends_with(".md") {
        return Some(p);
    }
    let candidate = format!("{}/SKILL.md", p.trim_end_matches('/'));
    files.contains_key(&candidate).then_some(candidate)
}

fn normalize(path: &str) -> String {
    path.trim_start_matches("./").replace('\\', "/")
}

/// A set of challenges sharing a name.
#[derive(Debug, Clone, Default)]
pub struct Pack {
    pub name: String,
    pub challenges: Vec<Challenge>,
    /// Challenge folders that couldn't be read, with the reason. A broken
    /// challenge never stops the rest of a pack from loading.
    pub errors: Vec<(String, String)>,
}

/// Why a challenge couldn't be loaded at all.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("{0}: CHALLENGE.md must start with a `---` YAML frontmatter block")]
    NoFrontmatter(String),
    #[error("{0}: {1}")]
    Yaml(String, String),
    #[error("{0}: the folder is named `{1}` but the frontmatter id is `{2}`")]
    IdMismatch(String, String, String),
    #[error("{0}")]
    Io(String),
}

/// Split `---\nyaml\n---\nbody`.
pub fn split_frontmatter(text: &str) -> Option<(&str, &str)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = text.strip_prefix("---")?;
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))?;
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            let yaml = &rest[..offset];
            let body = &rest[offset + line.len()..];
            return Some((yaml, body));
        }
        offset += line.len();
    }
    None
}

/// Parse one challenge from its folder's files (`CHALLENGE.md` plus the rest).
pub fn parse_challenge(
    pack: &str,
    folder: &str,
    challenge_md: &str,
    files: BTreeMap<String, Vec<u8>>,
) -> Result<Challenge, LoadError> {
    let where_ = format!("{pack}/{folder}");
    let (yaml, body) =
        split_frontmatter(challenge_md).ok_or_else(|| LoadError::NoFrontmatter(where_.clone()))?;
    let spec: ChallengeSpec =
        serde_yaml::from_str(yaml).map_err(|e| LoadError::Yaml(where_.clone(), e.to_string()))?;
    if spec.id != folder {
        return Err(LoadError::IdMismatch(where_, folder.into(), spec.id));
    }
    let mut hasher_input = challenge_md.as_bytes().to_vec();
    for (k, v) in &files {
        hasher_input.extend_from_slice(b"\0");
        hasher_input.extend_from_slice(k.as_bytes());
        hasher_input.extend_from_slice(b"\0");
        hasher_input.extend_from_slice(&crate::sha256_hex(v).into_bytes());
    }
    Ok(Challenge {
        pack: pack.into(),
        spec,
        brief: body.trim().to_string(),
        files,
        content_hash: crate::sha256_hex(&hasher_input),
    })
}

/// Load a pack from `(path, bytes)` pairs, paths relative to the pack root
/// (`csv-dates/CHALLENGE.md`, `csv-dates/fixtures/a.csv`, …).
pub fn load_pack_files<I>(name: &str, files: I) -> Pack
where
    I: IntoIterator<Item = (String, Vec<u8>)>,
{
    let mut by_folder: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    for (path, bytes) in files {
        let path = normalize(&path);
        let Some((folder, rest)) = path.split_once('/') else {
            continue;
        };
        by_folder
            .entry(folder.to_string())
            .or_default()
            .insert(rest.to_string(), bytes);
    }
    let mut pack = Pack {
        name: name.into(),
        ..Default::default()
    };
    for (folder, mut files) in by_folder {
        let Some(md) = files.remove("CHALLENGE.md") else {
            continue;
        };
        let md = match String::from_utf8(md) {
            Ok(s) => s,
            Err(_) => {
                pack.errors
                    .push((folder, "CHALLENGE.md isn't UTF-8".into()));
                continue;
            }
        };
        match parse_challenge(name, &folder, &md, files) {
            Ok(c) => pack.challenges.push(c),
            Err(e) => pack.errors.push((folder, e.to_string())),
        }
    }
    pack
}

/// Load a pack from a folder on disk. The pack name defaults to the folder name.
pub fn load_pack_dir(name: &str, dir: &Path) -> Result<Pack, LoadError> {
    let mut files = Vec::new();
    collect(dir, dir, &mut files, 0)?;
    Ok(load_pack_files(name, files))
}

fn collect(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, Vec<u8>)>,
    depth: usize,
) -> Result<(), LoadError> {
    if depth > 8 {
        return Ok(());
    }
    let entries =
        std::fs::read_dir(dir).map_err(|e| LoadError::Io(format!("{}: {e}", dir.display())))?;
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') && name != ".claude" {
            continue;
        }
        let ft = entry
            .file_type()
            .map_err(|e| LoadError::Io(e.to_string()))?;
        let path = entry.path();
        if ft.is_dir() {
            collect(root, &path, out, depth + 1)?;
        } else if ft.is_file() {
            let meta = entry.metadata().map_err(|e| LoadError::Io(e.to_string()))?;
            if meta.len() as usize > MAX_CHALLENGE_FILE_BYTES {
                continue; // validate() reports missing files a task needs
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = std::fs::read(&path)
                .map_err(|e| LoadError::Io(format!("{}: {e}", path.display())))?;
            out.push((rel, bytes));
        }
        // Symlinks are skipped on purpose: a pack can't reach outside itself.
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MD: &str = "---\nid: hello\ntitle: Hello\ndifficulty: 1\ntasks:\n  - id: t\n    prompt: say hi\n    graders:\n      - type: contains\n        value: hi\n---\n# Brief\nSay hi.\n";

    #[test]
    fn parses_a_challenge() {
        let pack = load_pack_files(
            "core",
            vec![("hello/CHALLENGE.md".to_string(), MD.as_bytes().to_vec())],
        );
        assert!(pack.errors.is_empty(), "{:?}", pack.errors);
        let c = &pack.challenges[0];
        assert_eq!(c.global_id(), "core/hello");
        assert_eq!(c.brief, "# Brief\nSay hi.");
        assert_eq!(c.spec.modes.len(), 5);
        assert_eq!(c.spec.budget.skill_tokens, 2000);
    }

    #[test]
    fn unknown_keys_are_errors_not_silent() {
        let bad = MD.replace("value: hi", "valeu: hi");
        let pack = load_pack_files(
            "core",
            vec![("hello/CHALLENGE.md".to_string(), bad.into_bytes())],
        );
        assert!(pack.challenges.is_empty());
        assert!(pack.errors[0].1.contains("valeu"), "{:?}", pack.errors);
    }

    #[test]
    fn folder_must_match_id() {
        let pack = load_pack_files(
            "core",
            vec![("other/CHALLENGE.md".to_string(), MD.as_bytes().to_vec())],
        );
        assert!(pack.errors[0].1.contains("frontmatter id"));
    }

    #[test]
    fn hash_changes_with_fixtures() {
        let a = load_pack_files(
            "p",
            vec![
                ("hello/CHALLENGE.md".into(), MD.as_bytes().to_vec()),
                ("hello/f.txt".into(), b"1".to_vec()),
            ],
        );
        let b = load_pack_files(
            "p",
            vec![
                ("hello/CHALLENGE.md".into(), MD.as_bytes().to_vec()),
                ("hello/f.txt".into(), b"2".to_vec()),
            ],
        );
        assert_ne!(a.challenges[0].content_hash, b.challenges[0].content_hash);
    }
}
