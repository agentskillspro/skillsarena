//! Names: account handles (`@alice`), skill names and full skill references
//! (`@alice/review-pr`).
//!
//! Handles are part of every published skill's name, so they are deliberately
//! boring: lowercase ASCII letters, digits and single hyphens.

use std::fmt;

/// Handles nobody can take: they collide with routes or would read as official.
pub const RESERVED_HANDLES: &[&str] = &[
    "admin",
    "administrator",
    "api",
    "v1",
    "local",
    "core",
    "skillsarena",
    "system",
    "root",
    "support",
    "help",
    "settings",
    "device",
    "login",
    "logout",
    "auth",
    "static",
    "assets",
    "anonymous",
    "agentskillspro",
    "staff",
    "me",
];

/// Why a name was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    #[error("`{0}` must be {1}–{2} characters")]
    Length(String, usize, usize),
    #[error(
        "`{0}` may only contain lowercase letters, digits and single hyphens, and must start with a letter or digit"
    )]
    Charset(String),
    #[error("`{0}` is reserved")]
    Reserved(String),
    #[error("`{0}` isn't a skill reference; expected @handle/skill-name")]
    Reference(String),
}

fn check_charset(s: &str) -> bool {
    let bytes = s.as_bytes();
    !bytes.is_empty()
        && bytes[0].is_ascii_alphanumeric()
        && !s.ends_with('-')
        && !s.contains("--")
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

/// Validate an account handle (without the leading `@`).
pub fn validate_handle(handle: &str) -> Result<(), NameError> {
    if !(3..=32).contains(&handle.len()) {
        return Err(NameError::Length(handle.into(), 3, 32));
    }
    if !check_charset(handle) {
        return Err(NameError::Charset(handle.into()));
    }
    if RESERVED_HANDLES.contains(&handle) {
        return Err(NameError::Reserved(handle.into()));
    }
    Ok(())
}

/// Validate a skill name: the SKILL.md frontmatter `name`.
pub fn validate_skill_name(name: &str) -> Result<(), NameError> {
    if !(1..=64).contains(&name.len()) {
        return Err(NameError::Length(name.into(), 1, 64));
    }
    if !check_charset(name) {
        return Err(NameError::Charset(name.into()));
    }
    Ok(())
}

/// Turn whatever an identity provider gave us (`Alice.Smith@acme.com`,
/// `alice_smith`) into a handle candidate. The caller adds `-2`, `-3`… on
/// collision with [`derive_handle`].
pub fn handle_candidate(raw: &str) -> String {
    let local = raw.split('@').next().unwrap_or(raw);
    let mut out = String::with_capacity(local.len());
    for ch in local.chars() {
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let mut out = out.trim_matches('-').to_string();
    out.truncate(28);
    let out = out.trim_end_matches('-').to_string();
    match out.len() {
        0 => "user".into(),
        1 | 2 => format!("{out}-user"),
        _ => out,
    }
}

/// Pick a free, valid handle for a new account.
pub fn derive_handle(raw: &str, taken: impl Fn(&str) -> bool) -> String {
    let base = handle_candidate(raw);
    let base = if validate_handle(&base).is_ok() {
        base
    } else {
        format!("{base}-user")
    };
    if !taken(&base) && validate_handle(&base).is_ok() {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|h| !taken(h) && validate_handle(h).is_ok())
        .expect("an unbounded range always finds a free handle")
}

/// A published skill's full name: `@handle/name`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SkillRef {
    pub handle: String,
    pub name: String,
}

impl SkillRef {
    /// Parse `@handle/name` (the `@` is optional).
    pub fn parse(s: &str) -> Result<Self, NameError> {
        let t = s.strip_prefix('@').unwrap_or(s);
        let (handle, name) = t
            .split_once('/')
            .ok_or_else(|| NameError::Reference(s.into()))?;
        // Reserved handles are still valid *references* (e.g. `@local/x` in
        // solo mode); only registration refuses them.
        if !(3..=32).contains(&handle.len()) || !check_charset(handle) {
            return Err(NameError::Reference(s.into()));
        }
        validate_skill_name(name).map_err(|_| NameError::Reference(s.into()))?;
        Ok(Self {
            handle: handle.into(),
            name: name.into(),
        })
    }
}

impl fmt::Display for SkillRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "@{}/{}", self.handle, self.name)
    }
}

/// Pick the version for a new publish: explicit, else the frontmatter's,
/// else one patch above the latest, else `1.0.0`. Versions only go up.
pub fn next_version(
    explicit: Option<&str>,
    frontmatter: Option<&str>,
    latest: Option<&str>,
) -> Result<semver::Version, String> {
    let latest = latest
        .map(semver::Version::parse)
        .transpose()
        .map_err(|e| e.to_string())?;
    let chosen = match explicit.or(frontmatter) {
        Some(v) => semver::Version::parse(v.trim_start_matches('v'))
            .map_err(|e| format!("`{v}` isn't a semantic version ({e})"))?,
        None => match &latest {
            Some(l) => semver::Version::new(l.major, l.minor, l.patch + 1),
            None => semver::Version::new(1, 0, 0),
        },
    };
    if let Some(l) = latest
        && chosen <= l
    {
        return Err(format!(
            "version {chosen} must be greater than the latest published version {l}"
        ));
    }
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles() {
        assert!(validate_handle("alice").is_ok());
        assert!(validate_handle("al").is_err());
        assert!(validate_handle("Alice").is_err());
        assert!(validate_handle("a--b").is_err());
        assert!(validate_handle("-ab").is_err());
        assert!(validate_handle("admin").is_err());
    }

    #[test]
    fn candidates_from_identities() {
        assert_eq!(handle_candidate("Alice.Smith@acme.com"), "alice-smith");
        assert_eq!(handle_candidate("bo"), "bo-user");
        assert_eq!(handle_candidate("___"), "user");
        assert_eq!(handle_candidate("admin@acme.com"), "admin");
    }

    #[test]
    fn derive_skips_taken_and_reserved() {
        let taken = ["alice", "alice-2"];
        assert_eq!(
            derive_handle("alice@x.com", |h| taken.contains(&h)),
            "alice-3"
        );
        assert_eq!(derive_handle("admin@x.com", |_| false), "admin-user");
    }

    #[test]
    fn skill_refs() {
        let r = SkillRef::parse("@alice/review-pr").unwrap();
        assert_eq!(r.to_string(), "@alice/review-pr");
        assert!(SkillRef::parse("alice").is_err());
        assert!(SkillRef::parse("@alice/Review").is_err());
    }

    #[test]
    fn versions_only_go_up() {
        assert_eq!(next_version(None, None, None).unwrap().to_string(), "1.0.0");
        assert_eq!(
            next_version(None, None, Some("1.2.3")).unwrap().to_string(),
            "1.2.4"
        );
        assert_eq!(
            next_version(Some("2.0.0"), Some("1.0.0"), Some("1.2.3"))
                .unwrap()
                .to_string(),
            "2.0.0"
        );
        assert!(next_version(Some("1.0.0"), None, Some("1.2.3")).is_err());
        assert!(next_version(Some("nope"), None, None).is_err());
    }
}
