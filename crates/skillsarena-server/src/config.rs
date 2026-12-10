//! Configuration: built-in defaults, then `skillsarena.toml`, then
//! `SKILLSARENA_*` environment variables (which win).
//!
//! Every setting has one name. As an environment variable it's
//! `SKILLSARENA_<NAME>`; in the TOML file the first word is the table:
//! `SKILLSARENA_AUTH_MODE` is `[auth] mode`, `SKILLSARENA_PORT` is `port`.
//! Secrets (`OIDC_CLIENT_SECRET`, model API keys) are read from
//! the environment only; the loader refuses them in the file.

use serde::Serialize;
use skillsarena_runner::llm::ModelSpec;
use skillsarena_runner::sandbox::{BwrapSandbox, DockerSandbox, Sandbox};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Settings that must never be written in a config file.
const SECRETS: &[&str] = &["OIDC_CLIENT_SECRET"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    /// One person, no login. Refuses to listen beyond localhost unless told to.
    Solo,
    /// Accounts for everyone, through OIDC SSO and/or AgentSkillsPro.
    Connected,
}

#[derive(Debug, Clone)]
pub struct OidcConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    pub scopes: String,
    pub button_label: String,
    pub allow_unverified_email: bool,
}

#[derive(Debug, Clone)]
pub struct AspConfig {
    pub url: String,
    /// Only these AgentSkillsPro workspaces may sign in (empty = any).
    pub allowed_workspaces: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub enabled: bool,
    pub sandbox: Sandbox,
    /// Claude Code `--model`.
    pub model: Option<String>,
    /// Allow `sandbox = none` in connected mode (not recommended).
    pub allow_unsandboxed: bool,
    /// Where the sandbox reaches skillsarena's model gateway.
    pub gateway_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub public_url: Option<String>,
    pub data_dir: PathBuf,
    pub database_url: String,
    pub storage_dir: PathBuf,
    pub instance_name: String,

    pub auth_mode: AuthMode,
    pub insecure_solo: bool,
    /// Use `X-Forwarded-For` for client addresses (only behind a proxy you run).
    pub trust_proxy: bool,
    pub providers: Vec<String>,
    pub admin_emails: Vec<String>,
    pub allowed_email_domains: Vec<String>,
    pub session_ttl_days: i64,
    pub oidc: Option<OidcConfig>,
    pub asp: AspConfig,

    pub llm: Option<ModelSpec>,
    pub judge: Option<ModelSpec>,
    pub agent: AgentConfig,
    pub max_concurrent_runs: usize,
    pub play_samples: u32,
    pub daily_attempts: u32,

    pub challenge_dirs: Vec<PathBuf>,
    pub disable_builtin_challenges: bool,

    pub tokens_per_day: Option<u64>,
    pub tokens_per_user_per_day: Option<u64>,
    pub showdown_enabled: bool,
    pub showdown_samples: u32,
    pub live_minutes: u32,
}

/// A configuration problem: the server refuses to start.
#[derive(Debug, thiserror::Error)]
#[error("configuration: {0}")]
pub struct ConfigError(pub String);

/// Flatten `[table] key = value` to `TABLE_KEY` and `key = value` to `KEY`.
fn flatten(
    value: &toml::Value,
    prefix: &str,
    out: &mut BTreeMap<String, String>,
) -> Result<(), ConfigError> {
    match value {
        toml::Value::Table(t) => {
            for (k, v) in t {
                let key = if prefix.is_empty() {
                    k.to_ascii_uppercase()
                } else {
                    format!("{prefix}_{}", k.to_ascii_uppercase())
                };
                flatten(v, &key, out)?;
            }
        }
        toml::Value::Array(items) => {
            let parts: Vec<String> = items
                .iter()
                .map(|i| match i {
                    toml::Value::String(s) => Ok(s.clone()),
                    other => Ok(other.to_string()),
                })
                .collect::<Result<_, ConfigError>>()?;
            out.insert(prefix.replace('-', "_"), parts.join(","));
        }
        toml::Value::String(s) => {
            out.insert(prefix.replace('-', "_"), s.clone());
        }
        other => {
            out.insert(prefix.replace('-', "_"), other.to_string());
        }
    }
    Ok(())
}

/// Looks settings up in the environment, then the file.
pub struct Source {
    file: BTreeMap<String, String>,
    env: BTreeMap<String, String>,
}

impl Source {
    /// Read `SKILLSARENA_*` from the process environment and the TOML file.
    pub fn load(path: Option<&Path>) -> Result<Self, ConfigError> {
        let env = std::env::vars()
            .filter_map(|(k, v)| k.strip_prefix("SKILLSARENA_").map(|k| (k.to_string(), v)))
            .collect();
        Self::from_parts(path, env)
    }

    pub fn from_parts(
        path: Option<&Path>,
        env: BTreeMap<String, String>,
    ) -> Result<Self, ConfigError> {
        let mut file = BTreeMap::new();
        let path = path
            .map(Path::to_path_buf)
            .or_else(|| env.get("CONFIG").map(PathBuf::from));
        if let Some(p) = path {
            let text = std::fs::read_to_string(&p)
                .map_err(|e| ConfigError(format!("{}: {e}", p.display())))?;
            let value: toml::Value =
                toml::from_str(&text).map_err(|e| ConfigError(format!("{}: {e}", p.display())))?;
            flatten(&value, "", &mut file)?;
            for s in SECRETS {
                if file.contains_key(*s) {
                    return Err(ConfigError(format!(
                        "{} holds a secret ({}); set SKILLSARENA_{s} in the environment instead",
                        p.display(),
                        s.to_ascii_lowercase()
                    )));
                }
            }
        }
        Ok(Self { file, env })
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.env
            .get(key)
            .or_else(|| self.file.get(key))
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    fn list(&self, key: &str) -> Vec<String> {
        self.get(key)
            .map(|v| {
                v.split([',', ' ', ':'])
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn paths(&self, key: &str) -> Vec<PathBuf> {
        // Paths are colon-separated (like PATH), or comma-separated.
        self.get(key)
            .map(|v| {
                v.split([':', ','])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn flag(&self, key: &str) -> Result<bool, ConfigError> {
        match self
            .get(key)
            .as_deref()
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            None => Ok(false),
            Some("1" | "true" | "yes" | "on") => Ok(true),
            Some("0" | "false" | "no" | "off") => Ok(false),
            Some(other) => Err(ConfigError(format!(
                "SKILLSARENA_{key}: `{other}` isn't true or false"
            ))),
        }
    }

    fn num<T: std::str::FromStr>(&self, key: &str, default: T) -> Result<T, ConfigError> {
        match self.get(key) {
            None => Ok(default),
            Some(v) => v
                .parse()
                .map_err(|_| ConfigError(format!("SKILLSARENA_{key}: `{v}` isn't a number"))),
        }
    }

    fn model(&self, key: &str) -> Result<Option<ModelSpec>, ConfigError> {
        // `SKILLSARENA_LLM=…` in the environment, `[llm] model = …` in the file.
        let Some(name) = self.get(key).or_else(|| self.get(&format!("{key}_MODEL"))) else {
            return Ok(None);
        };
        let mut spec =
            ModelSpec::parse(&name).map_err(|e| ConfigError(format!("SKILLSARENA_{key}: {e}")))?;
        spec.base_url = self.get(&format!("{key}_BASE_URL"));
        spec.api_key_env = self.get(&format!("{key}_API_KEY_ENV"));
        Ok(Some(spec))
    }
}

fn default_data_dir() -> PathBuf {
    if Path::new("/.dockerenv").exists() {
        return PathBuf::from("/data");
    }
    std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".skillsarena/data"))
        .unwrap_or_else(|| PathBuf::from("./skillsarena-data"))
}

impl Config {
    pub fn from_source(src: &Source) -> Result<Self, ConfigError> {
        let data_dir = src
            .get("DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(default_data_dir);
        let database_url = src.get("DATABASE_URL").unwrap_or_else(|| {
            // Forward slashes: backslashes from Windows paths aren't valid in a URL.
            let path = data_dir
                .join("skillsarena.db")
                .display()
                .to_string()
                .replace('\\', "/");
            format!("sqlite://{path}?mode=rwc")
        });
        let storage_dir = src
            .get("STORAGE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| data_dir.join("bundles"));
        let public_url = src
            .get("PUBLIC_URL")
            .map(|u| u.trim_end_matches('/').to_string());
        if let Some(u) = &public_url {
            let parsed = url::Url::parse(u)
                .map_err(|e| ConfigError(format!("SKILLSARENA_PUBLIC_URL: {e}")))?;
            if !matches!(parsed.scheme(), "http" | "https") {
                return Err(ConfigError("SKILLSARENA_PUBLIC_URL must be http(s)".into()));
            }
        }

        let auth_mode = match src.get("AUTH_MODE").as_deref().unwrap_or("solo") {
            "solo" => AuthMode::Solo,
            "connected" => AuthMode::Connected,
            other => {
                return Err(ConfigError(format!(
                    "SKILLSARENA_AUTH_MODE: `{other}`; use solo or connected"
                )));
            }
        };
        let providers = {
            let p = src.list("AUTH_PROVIDERS");
            if p.is_empty() && auth_mode == AuthMode::Connected {
                let mut d = vec![];
                if src.get("OIDC_ISSUER").is_some() {
                    d.push("oidc".to_string());
                }
                d.push("agentskillspro".to_string());
                d
            } else {
                p
            }
        };
        for p in &providers {
            if !matches!(p.as_str(), "oidc" | "agentskillspro") {
                return Err(ConfigError(format!(
                    "SKILLSARENA_AUTH_PROVIDERS: unknown provider `{p}`; use oidc and/or agentskillspro"
                )));
            }
        }
        let oidc = if providers.iter().any(|p| p == "oidc") {
            let need = |k: &str| {
                src.get(k)
                    .ok_or_else(|| ConfigError(format!("the oidc provider needs SKILLSARENA_{k}")))
            };
            Some(OidcConfig {
                issuer: need("OIDC_ISSUER")?.trim_end_matches('/').to_string(),
                client_id: need("OIDC_CLIENT_ID")?,
                client_secret: need("OIDC_CLIENT_SECRET")?,
                scopes: src
                    .get("OIDC_SCOPES")
                    .unwrap_or_else(|| "openid email profile".into()),
                button_label: src
                    .get("OIDC_BUTTON_LABEL")
                    .unwrap_or_else(|| "Sign in with SSO".into()),
                allow_unverified_email: src.flag("OIDC_ALLOW_UNVERIFIED_EMAIL")?,
            })
        } else {
            None
        };

        let sandbox = match src.get("SANDBOX").as_deref().unwrap_or("docker") {
            "docker" | "podman" => {
                let d = DockerSandbox::default();
                Sandbox::Docker(DockerSandbox {
                    image: src.get("SANDBOX_IMAGE").unwrap_or(d.image),
                    network: src.get("SANDBOX_NETWORK").unwrap_or(d.network),
                    memory: src.get("SANDBOX_MEMORY").unwrap_or(d.memory),
                    cpus: src.get("SANDBOX_CPUS").unwrap_or(d.cpus),
                    pids: src.num("SANDBOX_PIDS", d.pids)?,
                    binary: src.get("SANDBOX_BINARY").unwrap_or_else(|| {
                        if src.get("SANDBOX").as_deref() == Some("podman") {
                            "podman".into()
                        } else {
                            d.binary
                        }
                    }),
                })
            }
            "bwrap" => Sandbox::Bwrap(BwrapSandbox {
                ro_binds: src.paths("SANDBOX_RO_BINDS"),
            }),
            "none" => Sandbox::None,
            other => {
                return Err(ConfigError(format!(
                    "SKILLSARENA_SANDBOX: `{other}`; use docker, podman, bwrap or none"
                )));
            }
        };
        let agent_enabled = match src.get("AGENT_RUNNER").as_deref().unwrap_or("off") {
            "off" | "false" | "0" => false,
            "claude-code" | "on" | "true" | "1" => true,
            other => {
                return Err(ConfigError(format!(
                    "SKILLSARENA_AGENT_RUNNER: `{other}`; use off or claude-code"
                )));
            }
        };

        let cfg = Config {
            host: src.get("HOST").unwrap_or_else(|| {
                if Path::new("/.dockerenv").exists() {
                    "0.0.0.0".into()
                } else {
                    "127.0.0.1".into()
                }
            }),
            port: src.num("PORT", 8490)?,
            public_url,
            data_dir,
            database_url,
            storage_dir,
            instance_name: src
                .get("INSTANCE_NAME")
                .unwrap_or_else(|| "skillsarena".into()),
            auth_mode,
            insecure_solo: src.flag("INSECURE_SOLO")?,
            trust_proxy: src.flag("TRUST_PROXY")?,
            providers,
            admin_emails: src
                .list("ADMIN_EMAILS")
                .into_iter()
                .map(|e| e.to_ascii_lowercase())
                .collect(),
            allowed_email_domains: src
                .list("ALLOWED_EMAIL_DOMAINS")
                .into_iter()
                .map(|d| d.trim_start_matches('@').to_ascii_lowercase())
                .collect(),
            session_ttl_days: src.num("SESSION_TTL_DAYS", 30)?,
            oidc,
            asp: AspConfig {
                url: src
                    .get("ASP_URL")
                    .unwrap_or_else(|| "https://api.agentskillspro.com".into())
                    .trim_end_matches('/')
                    .to_string(),
                allowed_workspaces: src.list("ASP_ALLOWED_WORKSPACES"),
            },
            llm: src.model("LLM")?,
            judge: src.model("JUDGE")?,
            agent: AgentConfig {
                enabled: agent_enabled,
                sandbox,
                model: src.get("AGENT_MODEL"),
                allow_unsandboxed: src.flag("ALLOW_UNSANDBOXED")?,
                gateway_url: src.get("GATEWAY_URL"),
            },
            max_concurrent_runs: src.num("MAX_CONCURRENT_RUNS", 4)?,
            play_samples: src.num("PLAY_SAMPLES", 1)?,
            daily_attempts: src.num("DAILY_ATTEMPTS", 5)?,
            challenge_dirs: src.paths("CHALLENGE_DIRS"),
            disable_builtin_challenges: src.flag("DISABLE_BUILTIN_CHALLENGES")?,
            tokens_per_day: src
                .get("BUDGET_TOKENS_PER_DAY")
                .map(|v| v.parse())
                .transpose()
                .map_err(|_| {
                    ConfigError("SKILLSARENA_BUDGET_TOKENS_PER_DAY isn't a number".into())
                })?,
            tokens_per_user_per_day: src
                .get("BUDGET_TOKENS_PER_USER_PER_DAY")
                .map(|v| v.parse())
                .transpose()
                .map_err(|_| {
                    ConfigError("SKILLSARENA_BUDGET_TOKENS_PER_USER_PER_DAY isn't a number".into())
                })?,
            showdown_enabled: src
                .get("SHOWDOWN_ENABLED")
                .map(|v| v != "0" && v != "false")
                .unwrap_or(true),
            showdown_samples: src.num("SHOWDOWN_SAMPLES", 3)?,
            live_minutes: src.num("LIVE_MINUTES", 10)?,
        };
        cfg.check()?;
        Ok(cfg)
    }

    /// Refuse unsafe or incomplete setups at boot, with a clear message.
    fn check(&self) -> Result<(), ConfigError> {
        match self.auth_mode {
            AuthMode::Solo => {
                let loopback = matches!(self.host.as_str(), "127.0.0.1" | "::1" | "localhost");
                if !loopback && !self.insecure_solo && !Path::new("/.dockerenv").exists() {
                    return Err(ConfigError(format!(
                        "solo mode has no login, so it only listens on localhost (got {}). Use SKILLSARENA_AUTH_MODE=connected \
                         for a shared instance, or SKILLSARENA_INSECURE_SOLO=1 if you really mean it",
                        self.host
                    )));
                }
            }
            AuthMode::Connected => {
                if self.public_url.is_none() {
                    return Err(ConfigError("connected mode needs SKILLSARENA_PUBLIC_URL (the address people open, e.g. https://arena.acme.internal)".into()));
                }
                if self.providers.is_empty() {
                    return Err(ConfigError("connected mode needs at least one sign-in provider (SKILLSARENA_AUTH_PROVIDERS=oidc,agentskillspro)".into()));
                }
                if self.agent.enabled
                    && self.agent.sandbox == Sandbox::None
                    && !self.agent.allow_unsandboxed
                {
                    return Err(ConfigError(
                        "the agent runner without a sandbox would run untrusted skills on this host. Use SKILLSARENA_SANDBOX=docker \
                         (or bwrap), or set SKILLSARENA_ALLOW_UNSANDBOXED=1 to accept the risk"
                            .into(),
                    ));
                }
            }
        }
        if self.max_concurrent_runs == 0 {
            return Err(ConfigError(
                "SKILLSARENA_MAX_CONCURRENT_RUNS must be at least 1".into(),
            ));
        }
        if self.showdown_samples == 0 || self.play_samples == 0 {
            return Err(ConfigError("sample counts must be at least 1".into()));
        }
        Ok(())
    }

    /// The origin browsers use (for cookies, CSRF and redirects).
    pub fn origin(&self) -> String {
        self.public_url.clone().unwrap_or_else(|| {
            format!(
                "http://{}:{}",
                if self.host == "0.0.0.0" {
                    "localhost"
                } else {
                    &self.host
                },
                self.port
            )
        })
    }

    pub fn secure_cookies(&self) -> bool {
        self.origin().starts_with("https://")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(pairs: &[(&str, &str)]) -> Source {
        Source::from_parts(
            None,
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
        .unwrap()
    }

    #[test]
    fn solo_defaults() {
        let c = Config::from_source(&src(&[("DATA_DIR", "/tmp/sa")])).unwrap();
        assert_eq!(c.auth_mode, AuthMode::Solo);
        assert_eq!(c.port, 8490);
        assert!(
            c.database_url
                .starts_with("sqlite:///tmp/sa/skillsarena.db"),
            "{}",
            c.database_url
        );
        assert!(!c.agent.enabled);
    }

    #[test]
    fn solo_refuses_public_bind() {
        if Path::new("/.dockerenv").exists() {
            return;
        }
        let e = Config::from_source(&src(&[("HOST", "0.0.0.0")])).unwrap_err();
        assert!(e.0.contains("localhost"));
        assert!(Config::from_source(&src(&[("HOST", "0.0.0.0"), ("INSECURE_SOLO", "1")])).is_ok());
    }

    #[test]
    fn connected_needs_url_and_provider() {
        let e = Config::from_source(&src(&[("AUTH_MODE", "connected")])).unwrap_err();
        assert!(e.0.contains("PUBLIC_URL"));
        let c = Config::from_source(&src(&[
            ("AUTH_MODE", "connected"),
            ("PUBLIC_URL", "https://a.b/"),
        ]))
        .unwrap();
        assert_eq!(c.providers, vec!["agentskillspro"]);
        assert!(c.secure_cookies());
        let e = Config::from_source(&src(&[
            ("AUTH_MODE", "connected"),
            ("PUBLIC_URL", "https://a.b/"),
            ("AUTH_PROVIDERS", "oidc"),
        ]))
        .unwrap_err();
        assert!(e.0.contains("OIDC_ISSUER"));
    }

    #[test]
    fn connected_agent_needs_a_sandbox() {
        let base = [
            ("AUTH_MODE", "connected"),
            ("PUBLIC_URL", "https://a.b"),
            ("AGENT_RUNNER", "claude-code"),
        ];
        assert!(Config::from_source(&src(&base)).is_ok()); // docker by default
        let mut v = base.to_vec();
        v.push(("SANDBOX", "none"));
        assert!(
            Config::from_source(&src(&v))
                .unwrap_err()
                .0
                .contains("sandbox")
        );
        v.push(("ALLOW_UNSANDBOXED", "1"));
        assert!(Config::from_source(&src(&v)).is_ok());
    }

    #[test]
    fn toml_flattens_and_env_wins_and_secrets_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("skillsarena.toml");
        std::fs::write(&p, "port = 9000\n[auth]\nmode = \"solo\"\n[llm]\nbase_url = \"http://localhost:11434/v1\"\n[challenge]\ndirs = [\"/a\", \"/b\"]\n").unwrap();
        let mut env = BTreeMap::new();
        env.insert("LLM".to_string(), "openai-compatible/llama3".to_string());
        env.insert("PORT".to_string(), "9100".to_string());
        let s = Source::from_parts(Some(&p), env).unwrap();
        let c = Config::from_source(&s).unwrap();
        assert_eq!(c.port, 9100);
        assert_eq!(
            c.llm.unwrap().base_url.as_deref(),
            Some("http://localhost:11434/v1")
        );
        assert_eq!(
            c.challenge_dirs,
            vec![PathBuf::from("/a"), PathBuf::from("/b")]
        );

        std::fs::write(&p, "[oidc]\nclient_secret = \"oops\"\n").unwrap();
        assert!(Source::from_parts(Some(&p), BTreeMap::new()).is_err());
    }
}
