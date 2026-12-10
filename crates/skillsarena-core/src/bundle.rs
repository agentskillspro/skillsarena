//! Skill bundles: a skill folder as `tar.zst`, with SKILL.md at its root.
//!
//! The same format the AgentSkillsPro marketplace and pruf use, so a skill
//! published to an internal arena can be republished there unchanged.
//! Unpacking refuses anything that could escape the bundle or hide a secret.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

/// Largest compressed bundle accepted.
pub const MAX_BUNDLE_BYTES: usize = 10 * 1024 * 1024;
/// Largest total unpacked size.
pub const MAX_UNPACKED_BYTES: usize = 20 * 1024 * 1024;
/// Most files in one skill.
pub const MAX_FILES: usize = 1000;

/// Folders never packed.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "__pycache__",
    ".venv",
    "venv",
];
/// Files never packed.
const SKIP_FILES: &[&str] = &[".DS_Store", "Thumbs.db"];

/// Why a bundle was refused.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum BundleError {
    #[error("the bundle is {0} bytes; the limit is {MAX_BUNDLE_BYTES}")]
    TooLarge(usize),
    #[error("the bundle unpacks to more than {MAX_UNPACKED_BYTES} bytes")]
    UnpackedTooLarge,
    #[error("the bundle has more than {MAX_FILES} files")]
    TooManyFiles,
    #[error("the bundle isn't valid tar.zst: {0}")]
    Corrupt(String),
    #[error("refusing `{0}`: paths must be relative and stay inside the skill")]
    UnsafePath(String),
    #[error("refusing `{0}`: links and special files aren't allowed")]
    UnsafeEntry(String),
    #[error("there's no SKILL.md at the root of the bundle")]
    NoSkillMd,
    #[error("SKILL.md isn't UTF-8 text")]
    NotUtf8,
    #[error(
        "`{0}` looks like a secret ({1}); remove it, or pass --include-sensitive-files if you're sure"
    )]
    Sensitive(String, &'static str),
    #[error("{0}")]
    Io(String),
}

/// An unpacked skill.
#[derive(Debug, Clone, PartialEq)]
pub struct Bundle {
    pub skill_md: String,
    /// Every file except SKILL.md, by relative path.
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Bundle {
    /// Every file including SKILL.md.
    pub fn all_files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut all = self.files.clone();
        all.insert("SKILL.md".into(), self.skill_md.clone().into_bytes());
        all
    }
}

/// Does this path look like it holds a secret? Returns why.
pub fn sensitive_reason(path: &str) -> Option<&'static str> {
    let lower = path.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    if name == ".env"
        || (name.starts_with(".env.") && !name.ends_with(".example") && !name.ends_with(".sample"))
    {
        return Some("an environment file");
    }
    if matches!(name, "id_rsa" | "id_ed25519" | "id_ecdsa" | "id_dsa") {
        return Some("an SSH private key");
    }
    if name.ends_with(".pem")
        || name.ends_with(".key")
        || name.ends_with(".p12")
        || name.ends_with(".pfx")
    {
        return Some("a key or certificate");
    }
    if matches!(
        name,
        ".npmrc"
            | ".pypirc"
            | ".netrc"
            | ".git-credentials"
            | "credentials.json"
            | "credentials"
            | "secrets.json"
            | "service-account.json"
    ) {
        return Some("a credentials file");
    }
    if lower.contains(".aws/") || lower.contains(".ssh/") || lower.contains(".gnupg/") {
        return Some("a credentials folder");
    }
    None
}

fn check_path(path: &str) -> Result<String, BundleError> {
    let p = path.trim_start_matches("./").replace('\\', "/");
    if p.is_empty() || p.starts_with('/') || p.contains(':') || p.split('/').any(|c| c == "..") {
        return Err(BundleError::UnsafePath(path.into()));
    }
    Ok(p.trim_end_matches('/').to_string())
}

/// Pack files (relative path → bytes) into a deterministic `tar.zst`:
/// sorted, zero mtimes, fixed modes, so the same skill always hashes the same.
pub fn pack_files(
    files: &BTreeMap<String, Vec<u8>>,
    allow_sensitive: bool,
) -> Result<Vec<u8>, BundleError> {
    if !files.contains_key("SKILL.md") {
        return Err(BundleError::NoSkillMd);
    }
    if files.len() > MAX_FILES {
        return Err(BundleError::TooManyFiles);
    }
    let mut tar_bytes = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_bytes);
        builder.mode(tar::HeaderMode::Deterministic);
        for (path, bytes) in files {
            let path = check_path(path)?;
            if !allow_sensitive && let Some(why) = sensitive_reason(&path) {
                return Err(BundleError::Sensitive(path, why));
            }
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_mtime(0);
            header.set_entry_type(tar::EntryType::Regular);
            header.set_cksum();
            builder
                .append_data(&mut header, &path, bytes.as_slice())
                .map_err(|e| BundleError::Io(e.to_string()))?;
        }
        builder
            .finish()
            .map_err(|e| BundleError::Io(e.to_string()))?;
    }
    let out =
        zstd::stream::encode_all(&tar_bytes[..], 19).map_err(|e| BundleError::Io(e.to_string()))?;
    if out.len() > MAX_BUNDLE_BYTES {
        return Err(BundleError::TooLarge(out.len()));
    }
    Ok(out)
}

/// Read a skill folder from disk (skipping VCS and build folders and symlinks).
pub fn read_dir(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, BundleError> {
    let mut out = BTreeMap::new();
    let mut total = 0usize;
    walk(dir, dir, &mut out, &mut total, 0)?;
    if !out.contains_key("SKILL.md") {
        return Err(BundleError::NoSkillMd);
    }
    Ok(out)
}

fn walk(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
    total: &mut usize,
    depth: usize,
) -> Result<(), BundleError> {
    if depth > 16 {
        return Ok(());
    }
    let rd =
        std::fs::read_dir(dir).map_err(|e| BundleError::Io(format!("{}: {e}", dir.display())))?;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let ft = entry
            .file_type()
            .map_err(|e| BundleError::Io(e.to_string()))?;
        if ft.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) {
                walk(root, &entry.path(), out, total, depth + 1)?;
            }
        } else if ft.is_file() && !SKIP_FILES.contains(&name.as_str()) {
            let bytes = std::fs::read(entry.path()).map_err(|e| BundleError::Io(e.to_string()))?;
            *total += bytes.len();
            if *total > MAX_UNPACKED_BYTES {
                return Err(BundleError::UnpackedTooLarge);
            }
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap_or(&entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(rel, bytes);
            if out.len() > MAX_FILES {
                return Err(BundleError::TooManyFiles);
            }
        }
    }
    Ok(())
}

/// Unpack and check a bundle. With `allow_sensitive = false`, likely secrets
/// are refused here too (the server re-checks what clients sent).
pub fn unpack(bytes: &[u8], allow_sensitive: bool) -> Result<Bundle, BundleError> {
    if bytes.len() > MAX_BUNDLE_BYTES {
        return Err(BundleError::TooLarge(bytes.len()));
    }
    let decoder =
        zstd::stream::Decoder::new(bytes).map_err(|e| BundleError::Corrupt(e.to_string()))?;
    // Bound decompression so a zip bomb can't exhaust memory.
    let mut raw = Vec::new();
    decoder
        .take(MAX_UNPACKED_BYTES as u64 + 64 * 1024 * 8)
        .read_to_end(&mut raw)
        .map_err(|e| BundleError::Corrupt(e.to_string()))?;
    let mut archive = tar::Archive::new(std::io::Cursor::new(raw));
    let mut files = BTreeMap::new();
    let mut total = 0usize;
    for entry in archive
        .entries()
        .map_err(|e| BundleError::Corrupt(e.to_string()))?
    {
        let mut entry = entry.map_err(|e| BundleError::Corrupt(e.to_string()))?;
        let path = entry
            .path()
            .map_err(|e| BundleError::Corrupt(e.to_string()))?
            .to_string_lossy()
            .to_string();
        match entry.header().entry_type() {
            tar::EntryType::Directory => continue,
            tar::EntryType::Regular | tar::EntryType::Continuous => {}
            // GNU long-name records are handled by the tar crate itself.
            tar::EntryType::XGlobalHeader | tar::EntryType::XHeader => continue,
            _ => return Err(BundleError::UnsafeEntry(path)),
        }
        let path = check_path(&path)?;
        if !allow_sensitive && let Some(why) = sensitive_reason(&path) {
            return Err(BundleError::Sensitive(path, why));
        }
        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|e| BundleError::Corrupt(e.to_string()))?;
        total += buf.len();
        if total > MAX_UNPACKED_BYTES {
            return Err(BundleError::UnpackedTooLarge);
        }
        files.insert(path, buf);
        if files.len() > MAX_FILES {
            return Err(BundleError::TooManyFiles);
        }
    }
    let skill_md = files.remove("SKILL.md").ok_or(BundleError::NoSkillMd)?;
    let skill_md = String::from_utf8(skill_md).map_err(|_| BundleError::NotUtf8)?;
    Ok(Bundle { skill_md, files })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(pairs: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.as_bytes().to_vec()))
            .collect()
    }

    #[test]
    fn round_trips_deterministically() {
        let f = files(&[
            ("SKILL.md", "---\nname: x\n---\nhi"),
            ("scripts/run.sh", "echo"),
        ]);
        let a = pack_files(&f, false).unwrap();
        let b = pack_files(&f, false).unwrap();
        assert_eq!(a, b);
        let u = unpack(&a, false).unwrap();
        assert_eq!(u.skill_md, "---\nname: x\n---\nhi");
        assert_eq!(u.files.keys().collect::<Vec<_>>(), vec!["scripts/run.sh"]);
    }

    #[test]
    fn refuses_secrets() {
        let f = files(&[("SKILL.md", "x"), (".env", "KEY=1")]);
        assert!(matches!(
            pack_files(&f, false),
            Err(BundleError::Sensitive(..))
        ));
        assert!(pack_files(&f, true).is_ok());
        assert!(sensitive_reason(".env.example").is_none());
        assert!(sensitive_reason("keys/server.pem").is_some());
    }

    #[test]
    fn refuses_traversal_and_links() {
        // Hand-build a tar with `../evil`.
        let mut raw = Vec::new();
        {
            let mut b = tar::Builder::new(&mut raw);
            let mut h = tar::Header::new_gnu();
            h.set_size(1);
            h.set_entry_type(tar::EntryType::Regular);
            // set_path refuses `..`, so write the name bytes directly.
            h.as_old_mut().name[..9].copy_from_slice(b"../evil\0\0");
            h.set_cksum();
            b.append(&h, &b"x"[..]).unwrap();
            b.finish().unwrap();
        }
        let z = zstd::stream::encode_all(&raw[..], 3).unwrap();
        assert!(matches!(unpack(&z, false), Err(BundleError::UnsafePath(_))));

        let mut raw = Vec::new();
        {
            let mut b = tar::Builder::new(&mut raw);
            let mut h = tar::Header::new_gnu();
            h.set_size(0);
            h.set_entry_type(tar::EntryType::Symlink);
            h.set_link_name("/etc/passwd").unwrap();
            h.set_path("SKILL.md").unwrap();
            h.set_cksum();
            b.append(&h, &b""[..]).unwrap();
            b.finish().unwrap();
        }
        let z = zstd::stream::encode_all(&raw[..], 3).unwrap();
        assert!(matches!(
            unpack(&z, false),
            Err(BundleError::UnsafeEntry(_))
        ));
    }

    #[test]
    fn needs_skill_md() {
        assert_eq!(
            pack_files(&files(&[("README.md", "x")]), false),
            Err(BundleError::NoSkillMd)
        );
        assert!(matches!(
            unpack(b"not zstd", false),
            Err(BundleError::Corrupt(_))
        ));
    }

    #[test]
    fn reads_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("SKILL.md"), "s").unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/config"), "x").unwrap();
        std::fs::create_dir(dir.path().join("ref")).unwrap();
        std::fs::write(dir.path().join("ref/a.md"), "a").unwrap();
        let f = read_dir(dir.path()).unwrap();
        assert_eq!(f.keys().collect::<Vec<_>>(), vec!["SKILL.md", "ref/a.md"]);
    }
}
