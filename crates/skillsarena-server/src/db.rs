//! The database: SQLite by default (one file in the data folder), Postgres
//! when `SKILLSARENA_DATABASE_URL` says so. One set of portable migrations
//! serves both.

use rand::RngExt;
use sha2::{Digest, Sha256};
use sqlx::any::{AnyConnectOptions, AnyPoolOptions};
use sqlx::{AnyPool, ConnectOptions, Executor};
use std::str::FromStr;
use std::time::Duration;

pub type Pool = AnyPool;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Connect and migrate.
pub async fn connect(url: &str) -> anyhow::Result<Pool> {
    sqlx::any::install_default_drivers();
    let sqlite = url.starts_with("sqlite:");
    if sqlite
        && let Some(path) = sqlite_path(url)
        && let Some(parent) = std::path::Path::new(&path).parent()
    {
        std::fs::create_dir_all(parent)?;
    }
    let opts = AnyConnectOptions::from_str(url)?.disable_statement_logging();
    let pool = AnyPoolOptions::new()
        // SQLite allows one writer; a single connection avoids "database is
        // locked" under load. In-memory databases must share one connection.
        .max_connections(if sqlite { 1 } else { 16 })
        .acquire_timeout(Duration::from_secs(30))
        .after_connect(move |conn, _| {
            Box::pin(async move {
                if sqlite {
                    conn.execute("PRAGMA foreign_keys = ON").await?;
                    conn.execute("PRAGMA busy_timeout = 5000").await?;
                    let _ = conn.execute("PRAGMA journal_mode = WAL").await;
                }
                Ok(())
            })
        })
        .connect_with(opts)
        .await?;
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}

fn sqlite_path(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("sqlite://")
        .or_else(|| url.strip_prefix("sqlite:"))?;
    let path = rest.split('?').next()?;
    (!path.is_empty() && !path.contains(":memory:")).then(|| path.to_string())
}

/// Now, as stored: RFC 3339 UTC with milliseconds (sorts as text).
pub fn now() -> String {
    ts(chrono::Utc::now())
}

pub fn ts(t: chrono::DateTime<chrono::Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

pub fn in_secs(secs: i64) -> String {
    ts(chrono::Utc::now() + chrono::Duration::seconds(secs))
}

pub fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// A new id: `<prefix>_<uuid v7>` (time-ordered).
pub fn id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::now_v7().simple())
}

const BASE62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// A random secret: `<prefix>_` + 40 base62 characters (~238 bits).
pub fn secret(prefix: &str) -> String {
    let mut rng = rand::rng();
    let s: String = (0..40)
        .map(|_| BASE62[rng.random_range(0..BASE62.len())] as char)
        .collect();
    format!("{prefix}_{s}")
}

/// How secrets are stored: SHA-256 hex. Tokens are high-entropy, so no salt.
pub fn hash_secret(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

/// Constant-time comparison for secrets.
pub fn secrets_equal(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Read a setting from `instance_meta`.
pub async fn meta(pool: &Pool, key: &str) -> anyhow::Result<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT value FROM instance_meta WHERE key = $1")
            .bind(key)
            .fetch_optional(pool)
            .await?,
    )
}

pub async fn set_meta(pool: &Pool, key: &str, value: &str) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO instance_meta (key, value) VALUES ($1, $2) ON CONFLICT (key) DO UPDATE SET value = $2")
        .bind(key)
        .bind(value)
        .execute(pool)
        .await?;
    Ok(())
}

/// The instance's stable id (also used as a salt for the daily challenge).
pub async fn instance_id(pool: &Pool) -> anyhow::Result<String> {
    if let Some(v) = meta(pool, "instance_id").await? {
        return Ok(v);
    }
    let v = id("inst");
    sqlx::query("INSERT INTO instance_meta (key, value) VALUES ('instance_id', $1) ON CONFLICT (key) DO NOTHING").bind(&v).execute(pool).await?;
    Ok(meta(pool, "instance_id").await?.unwrap_or(v))
}

pub async fn audit(
    pool: &Pool,
    user_id: Option<&str>,
    action: &str,
    target: Option<&str>,
    detail: Option<&str>,
) {
    let r = sqlx::query("INSERT INTO audit_log (id, at, user_id, action, target, detail) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(id("aud"))
        .bind(now())
        .bind(user_id)
        .bind(action)
        .bind(target)
        .bind(detail)
        .execute(pool)
        .await;
    if let Err(e) = r {
        tracing::warn!(error = %e, action, "writing the audit log failed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrates_in_memory() {
        let pool = connect("sqlite::memory:").await.unwrap();
        let id1 = instance_id(&pool).await.unwrap();
        assert_eq!(id1, instance_id(&pool).await.unwrap());
        set_meta(&pool, "k", "v").await.unwrap();
        set_meta(&pool, "k", "w").await.unwrap();
        assert_eq!(meta(&pool, "k").await.unwrap().as_deref(), Some("w"));
    }

    #[test]
    fn ids_and_secrets() {
        assert!(id("usr").starts_with("usr_"));
        let s = secret("sak");
        assert_eq!(s.len(), 44);
        assert_ne!(secret("sak"), s);
        assert!(secrets_equal(&hash_secret("a"), &hash_secret("a")));
        assert!(!secrets_equal(&hash_secret("a"), &hash_secret("b")));
        assert!(now() < in_secs(10));
    }

    #[test]
    fn sqlite_paths() {
        assert_eq!(
            sqlite_path("sqlite:///data/x.db?mode=rwc").as_deref(),
            Some("/data/x.db")
        );
        assert_eq!(sqlite_path("sqlite::memory:"), None);
    }
}
