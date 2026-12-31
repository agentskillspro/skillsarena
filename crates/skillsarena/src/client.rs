//! Talking to a skillsarena instance (and to AgentSkillsPro).
//!
//! Credentials live in `$SKILLSARENA_HOME/credentials.json` (default
//! `~/.skillsarena`), one entry per server, so you can be logged into your
//! company's arena and AgentSkillsPro at once. A saved token is only ever
//! sent to the server it was issued by.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

pub const ASP_DEFAULT: &str = "https://api.agentskillspro.com";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Saved {
    pub token: String,
    /// Created by `skillsarena login`, so `logout` may revoke it.
    #[serde(default)]
    pub created_by_login: bool,
    #[serde(default)]
    pub workspace_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Credentials {
    /// The instance used when `--url`/`SKILLSARENA_URL` aren't given.
    #[serde(default)]
    pub default: Option<String>,
    #[serde(default)]
    pub servers: BTreeMap<String, Saved>,
}

pub fn home() -> Result<PathBuf> {
    if let Some(h) = std::env::var_os("SKILLSARENA_HOME") {
        return Ok(PathBuf::from(h));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .context("can't find your home folder; set SKILLSARENA_HOME")?;
    Ok(PathBuf::from(home).join(".skillsarena"))
}

fn creds_path() -> Result<PathBuf> {
    Ok(home()?.join("credentials.json"))
}

impl Credentials {
    pub fn load() -> Result<Self> {
        let p = creds_path()?;
        match std::fs::read_to_string(&p) {
            Ok(s) => serde_json::from_str(&s)
                .with_context(|| format!("{} is corrupt; delete it and log in again", p.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("reading {}", p.display())),
        }
    }

    /// Write atomically with owner-only permissions; refuse to write through a symlink.
    pub fn save(&self) -> Result<()> {
        let p = creds_path()?;
        let dir = p.parent().expect("has parent");
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
            bail!(
                "{} is a symlink; refusing to write credentials through it",
                p.display()
            );
        }
        let tmp = p.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts.open(&tmp)?;
            f.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, &p)?;
        Ok(())
    }
}

/// Normalise a server URL (scheme + host + port, no trailing slash).
pub fn normalize_url(u: &str) -> Result<String> {
    let u = u.trim().trim_end_matches('/');
    let with_scheme = if u.contains("://") {
        u.to_string()
    } else if u.starts_with("localhost") || u.starts_with("127.0.0.1") {
        format!("http://{u}")
    } else {
        format!("https://{u}")
    };
    let parsed = reqwest::Url::parse(&with_scheme).with_context(|| format!("`{u}` isn't a URL"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("put credentials in SKILLSARENA_API_KEY, not in the URL");
    }
    let local = matches!(
        parsed.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    );
    match parsed.scheme() {
        "https" => {}
        "http" if local => {}
        "http" if std::env::var("SKILLSARENA_ALLOW_INSECURE_HTTP").is_ok_and(|v| v == "1") => {}
        "http" => bail!(
            "refusing plain http to {u}: your token would cross the network unencrypted. Use https, or set SKILLSARENA_ALLOW_INSECURE_HTTP=1 on a trusted network"
        ),
        other => bail!("unsupported scheme {other}"),
    }
    Ok(with_scheme.trim_end_matches('/').to_string())
}

/// An API error with the server's message.
#[derive(Debug)]
pub struct HttpError {
    pub status: u16,
    pub message: String,
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (HTTP {})", self.message, self.status)
    }
}

impl std::error::Error for HttpError {}

pub struct Client {
    pub base: String,
    pub token: Option<String>,
    http: reqwest::Client,
}

impl Client {
    pub fn new(base: &str, token: Option<String>) -> Result<Self> {
        Ok(Self {
            base: normalize_url(base)?,
            token,
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(120))
                .user_agent(format!(
                    "skillsarena/{} ({}-{})",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ))
                .build()?,
        })
    }

    /// The instance from `--url`, `SKILLSARENA_URL` or the last login; with
    /// `SKILLSARENA_API_KEY` or the saved token for exactly that server.
    pub fn instance(url: Option<&str>) -> Result<Self> {
        let creds = Credentials::load()?;
        let base = match url
            .map(str::to_string)
            .or_else(|| std::env::var("SKILLSARENA_URL").ok())
            .or(creds.default.clone())
        {
            Some(u) => normalize_url(&u)?,
            None => bail!(
                "which arena? Pass --url https://arena.example.com (or set SKILLSARENA_URL), or run `skillsarena login --url …` once"
            ),
        };
        let token = std::env::var("SKILLSARENA_API_KEY")
            .ok()
            .filter(|t| !t.is_empty())
            .or_else(|| creds.servers.get(&base).map(|s| s.token.clone()));
        Self::new(&base, token)
    }

    /// AgentSkillsPro, with `ASP_API_KEY`, a `skillsarena login --asp`, or
    /// (for the default endpoint) an existing pruf login.
    pub fn asp() -> Result<Self> {
        let base = normalize_url(
            &std::env::var("SKILLSARENA_ASP_URL").unwrap_or_else(|_| ASP_DEFAULT.into()),
        )?;
        let creds = Credentials::load()?;
        let token = std::env::var("ASP_API_KEY")
            .ok()
            .filter(|t| !t.is_empty())
            .or_else(|| creds.servers.get(&base).map(|s| s.token.clone()))
            .or_else(|| {
                if base == ASP_DEFAULT {
                    borrowed_pruf_login()
                } else {
                    None
                }
            });
        Self::new(&base, token)
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let req = match &self.token {
            Some(t) => req.bearer_auth(t),
            None => req,
        };
        let mut last = None;
        for attempt in 0..3 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(600 * attempt)).await;
            }
            let r = req
                .try_clone()
                .expect("cloneable request")
                .send()
                .await
                .with_context(|| format!("couldn't reach {}", self.base))?;
            // Servers that scale to zero answer 502–504 while waking up.
            if matches!(r.status().as_u16(), 502..=504) {
                last = Some(r);
                continue;
            }
            return Ok(r);
        }
        Ok(last.expect("at least one attempt"))
    }

    async fn check(r: reqwest::Response) -> Result<reqwest::Response> {
        if r.status().is_success() {
            return Ok(r);
        }
        let status = r.status().as_u16();
        let body = r.text().await.unwrap_or_default();
        let message = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| {
                v["error"]
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| v["message"].as_str().map(str::to_string))
            })
            .unwrap_or_else(|| body.chars().take(200).collect());
        let message = if status == 401 {
            format!("{message}: run `skillsarena login`")
        } else {
            message
        };
        Err(HttpError { status, message }.into())
    }

    pub async fn get(&self, path: &str) -> Result<serde_json::Value> {
        let r = self
            .send(self.http.get(format!("{}{path}", self.base)))
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    pub async fn get_bytes(&self, path: &str) -> Result<(Vec<u8>, reqwest::header::HeaderMap)> {
        let r = Self::check(
            self.send(self.http.get(format!("{}{path}", self.base)))
                .await?,
        )
        .await?;
        let h = r.headers().clone();
        Ok((r.bytes().await?.to_vec(), h))
    }

    pub async fn post(&self, path: &str, body: &serde_json::Value) -> Result<serde_json::Value> {
        let r = self
            .send(self.http.post(format!("{}{path}", self.base)).json(body))
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    /// POST returning the raw response (for device polling, where non-2xx is normal).
    pub async fn post_raw(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<(u16, serde_json::Value)> {
        let r = self
            .send(self.http.post(format!("{}{path}", self.base)).json(body))
            .await?;
        let status = r.status().as_u16();
        Ok((status, r.json().await.unwrap_or(serde_json::Value::Null)))
    }

    pub async fn post_bytes(
        &self,
        path: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<serde_json::Value> {
        let r = self
            .send(
                self.http
                    .post(format!("{}{path}", self.base))
                    .header("content-type", content_type)
                    .body(bytes),
            )
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    pub async fn delete(&self, path: &str) -> Result<()> {
        Self::check(
            self.send(self.http.delete(format!("{}{path}", self.base)))
                .await?,
        )
        .await?;
        Ok(())
    }

    pub async fn put_presigned(&self, url: &str, bytes: Vec<u8>) -> Result<()> {
        // No bearer token: the presigned URL is the grant.
        let r = self
            .http
            .put(url)
            .header("content-type", "application/zstd")
            .body(bytes)
            .send()
            .await
            .context("couldn't reach the bundle store")?;
        anyhow::ensure!(
            r.status().is_success(),
            "the bundle store rejected the upload ({})",
            r.status()
        );
        Ok(())
    }

    /// Fail clearly if the server lacks a feature.
    pub async fn require(&self, capability: &str) -> Result<()> {
        let v = self.get("/v1/capabilities").await.with_context(|| {
            format!(
                "{} doesn't look like a skillsarena or AgentSkillsPro server",
                self.base
            )
        })?;
        let caps: Vec<&str> = v["capabilities"]
            .as_array()
            .map(|a| a.iter().filter_map(|c| c.as_str()).collect())
            .unwrap_or_default();
        if !caps.contains(&capability) {
            bail!("{} doesn't support `{capability}`", self.base);
        }
        Ok(())
    }
}

/// An existing `pruf login` (same AgentSkillsPro account).
fn borrowed_pruf_login() -> Option<String> {
    let home = std::env::var_os("PRUF_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".pruf")))?;
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(home.join("credentials.json")).ok()?).ok()?;
    let endpoint = v["endpoint"]
        .as_str()
        .unwrap_or(ASP_DEFAULT)
        .trim_end_matches('/');
    (endpoint == ASP_DEFAULT)
        .then(|| v["token"].as_str().map(str::to_string))
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(
            normalize_url("arena.acme.com/").unwrap(),
            "https://arena.acme.com"
        );
        assert_eq!(
            normalize_url("localhost:8490").unwrap(),
            "http://localhost:8490"
        );
        assert!(normalize_url("http://arena.acme.com").is_err());
        assert!(normalize_url("https://user:pw@arena.acme.com").is_err());
    }
}
