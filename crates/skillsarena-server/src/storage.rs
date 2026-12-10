//! Where skill bundles live. Files on disk today; the trait leaves room for
//! S3-compatible storage.

use async_trait::async_trait;
use std::path::PathBuf;

#[async_trait]
pub trait BlobStore: Send + Sync {
    async fn put(&self, key: &str, bytes: &[u8]) -> anyhow::Result<()>;
    async fn get(&self, key: &str) -> anyhow::Result<Option<Vec<u8>>>;
}

pub struct FsStore {
    root: PathBuf,
}

impl FsStore {
    pub fn new(root: PathBuf) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    fn path(&self, key: &str) -> anyhow::Result<PathBuf> {
        // Keys are built by the server, but never let one escape the root.
        anyhow::ensure!(
            !key.is_empty()
                && !key.starts_with('/')
                && !key.split('/').any(|c| c == ".." || c.is_empty()),
            "bad storage key"
        );
        Ok(self.root.join(key))
    }
}

#[async_trait]
impl BlobStore for FsStore {
    async fn put(&self, key: &str, bytes: &[u8]) -> anyhow::Result<()> {
        let path = self.path(key)?;
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        // Write then rename, so a crash never leaves half a bundle.
        let tmp = path.with_extension("partial");
        tokio::fs::write(&tmp, bytes).await?;
        tokio::fs::rename(&tmp, &path).await?;
        Ok(())
    }

    async fn get(&self, key: &str) -> anyhow::Result<Option<Vec<u8>>> {
        match tokio::fs::read(self.path(key)?).await {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trip_and_refuses_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let s = FsStore::new(dir.path().to_path_buf()).unwrap();
        s.put("usr_1/x/1.0.0.tar.zst", b"abc").await.unwrap();
        assert_eq!(
            s.get("usr_1/x/1.0.0.tar.zst").await.unwrap().unwrap(),
            b"abc"
        );
        assert!(s.get("nope").await.unwrap().is_none());
        assert!(s.put("../evil", b"x").await.is_err());
        assert!(s.put("/abs", b"x").await.is_err());
    }
}
