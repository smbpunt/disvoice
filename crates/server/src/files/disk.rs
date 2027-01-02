//! Contents on the disk: `<data>/files/ab/abcd…` (the two first characters
//! of the hash as sub-folder), written first in `<data>/files/tmp/` and
//! renamed once complete. Every access goes through `tokio::fs`.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::io::AsyncWriteExt;

use super::blob::{BlobHash, BlobStore, BlobWriter};
use super::quota::DiskSpace;

/// Folder of the contents, in the data folder.
const FILES_DIR: &str = "files";
/// Folder of the contents being written, in `files/`.
const TMP_DIR: &str = "tmp";

/// Contents stored on the disk.
#[derive(Debug, Clone)]
pub(crate) struct DiskBlobs {
    root: PathBuf,
    tmp: PathBuf,
    /// Number of the next temporary file: unique for this start, the
    /// temporary folder being emptied at each start.
    next: Arc<AtomicU64>,
}

impl DiskBlobs {
    /// Creates the folders and empties the temporary one (uploads cut by a
    /// stop). Blocking: called at startup, outside any Tokio task.
    pub(crate) fn prepare(data_dir: &Path) -> io::Result<Self> {
        let root = data_dir.join(FILES_DIR);
        let tmp = root.join(TMP_DIR);
        if tmp.exists() {
            std::fs::remove_dir_all(&tmp)?;
        }
        std::fs::create_dir_all(&tmp)?;
        Ok(Self {
            root,
            tmp,
            next: Arc::new(AtomicU64::new(1)),
        })
    }

    fn path(&self, hash: &BlobHash) -> PathBuf {
        self.root.join(hash.shard()).join(hash.as_str())
    }

    /// Creates a new empty file in the temporary folder, for a picture
    /// downloaded by a link preview (F413): erased by its owner, or at the
    /// next start with the folder.
    pub(crate) async fn download_file(&self) -> io::Result<(tokio::fs::File, PathBuf)> {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let path = self.tmp.join(format!("{number}.download"));
        let file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .await?;
        Ok((file, path))
    }
}

/// Space of the disk that carries `path`, as `statvfs` tells it: free bytes
/// are those available to the server, not to `root`. Blocking.
#[cfg(unix)]
pub(crate) fn disk_space(path: &Path) -> io::Result<DiskSpace> {
    let stats = rustix::fs::statvfs(path)?;
    Ok(DiskSpace {
        free: stats.f_bavail.saturating_mul(stats.f_frsize),
        total: stats.f_blocks.saturating_mul(stats.f_frsize),
    })
}

/// Outside Unix, the space of the disk is unknown: no disk alert.
#[cfg(not(unix))]
pub(crate) fn disk_space(_path: &Path) -> io::Result<DiskSpace> {
    Err(io::ErrorKind::Unsupported.into())
}

impl BlobStore for DiskBlobs {
    type Writer = DiskWriter;
    type Reader = tokio::fs::File;

    async fn create(&self) -> io::Result<DiskWriter> {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let tmp = self.tmp.join(format!("{number}.part"));
        let file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .await?;
        Ok(DiskWriter {
            file: Some(file),
            tmp,
            root: self.root.clone(),
            committed: false,
        })
    }

    async fn open(&self, hash: &BlobHash) -> io::Result<(tokio::fs::File, u64)> {
        let file = tokio::fs::File::open(self.path(hash)).await?;
        let length = file.metadata().await?.len();
        Ok((file, length))
    }

    async fn remove(&self, hash: &BlobHash) -> io::Result<()> {
        match tokio::fs::remove_file(self.path(hash)).await {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    async fn space(&self) -> io::Result<DiskSpace> {
        let root = self.root.clone();
        tokio::task::spawn_blocking(move || disk_space(&root))
            .await
            .map_err(io::Error::other)?
    }

    /// Any other file than a content is ignored.
    async fn stored(&self) -> io::Result<Vec<BlobHash>> {
        let mut hashes = Vec::new();
        let mut shards = tokio::fs::read_dir(&self.root).await?;
        while let Some(shard) = shards.next_entry().await? {
            let name = shard.file_name();
            let is_shard = name.len() == 2 && shard.file_type().await?.is_dir();
            if !is_shard {
                continue;
            }
            let mut files = tokio::fs::read_dir(shard.path()).await?;
            while let Some(file) = files.next_entry().await? {
                let parsed = file.file_name().to_str().and_then(BlobHash::parse);
                if let Some(hash) = parsed.filter(|hash| hash.shard() == name) {
                    hashes.push(hash);
                }
            }
        }
        Ok(hashes)
    }
}

/// Makes a rename in `folder` durable before the database records the
/// content. Unix only: Windows cannot open a folder through the standard
/// library, and NTFS journals its metadata.
async fn sync_folder(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    tokio::fs::File::open(folder).await?.sync_all().await?;
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

/// Content being written in the temporary folder.
#[derive(Debug)]
pub(crate) struct DiskWriter {
    file: Option<tokio::fs::File>,
    tmp: PathBuf,
    root: PathBuf,
    committed: bool,
}

impl BlobWriter for DiskWriter {
    async fn write(&mut self, chunk: &[u8]) -> io::Result<()> {
        match self.file.as_mut() {
            Some(file) => file.write_all(chunk).await,
            None => Err(io::Error::other("content already closed")),
        }
    }

    async fn commit(mut self, hash: &BlobHash) -> io::Result<()> {
        if let Some(mut file) = self.file.take() {
            file.flush().await?;
            // On the disk before the rename makes it visible under its hash.
            file.sync_all().await?;
        }
        let shard = self.root.join(hash.shard());
        tokio::fs::create_dir_all(&shard).await?;
        let destination = shard.join(hash.as_str());
        if tokio::fs::try_exists(&destination).await? {
            // Same content already stored: the copy goes.
            tokio::fs::remove_file(&self.tmp).await?;
        } else {
            tokio::fs::rename(&self.tmp, &destination).await?;
            sync_folder(&shard).await?;
        }
        self.committed = true;
        Ok(())
    }
}

impl Drop for DiskWriter {
    /// An unfinished content is erased off the dropping task; without a
    /// runtime (server stopping), the next start empties the folder.
    fn drop(&mut self) {
        if self.committed {
            return;
        }
        let file = self.file.take();
        let tmp = self.tmp.clone();
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                drop(file);
                if let Err(error) = tokio::fs::remove_file(&tmp).await {
                    tracing::warn!("temporary file {} not erased: {error}", tmp.display());
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};
    use tokio::io::AsyncReadExt;

    use super::*;

    fn hash_of(bytes: &[u8]) -> BlobHash {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        BlobHash::finish(hasher)
    }

    async fn tmp_files(blobs: &DiskBlobs) -> usize {
        let mut count = 0;
        let mut entries = tokio::fs::read_dir(&blobs.tmp).await.unwrap();
        while entries.next_entry().await.unwrap().is_some() {
            count += 1;
        }
        count
    }

    #[tokio::test]
    async fn a_committed_content_is_stored_under_its_hash() {
        let data = tempfile::tempdir().unwrap();
        let blobs = DiskBlobs::prepare(data.path()).unwrap();
        let hash = hash_of(b"bonjour");
        let mut writer = blobs.create().await.unwrap();
        writer.write(b"bon").await.unwrap();
        writer.write(b"jour").await.unwrap();
        writer.commit(&hash).await.unwrap();
        let path = data
            .path()
            .join("files")
            .join(hash.shard())
            .join(hash.as_str());
        assert_eq!(std::fs::read(&path).unwrap(), b"bonjour");
        let (mut file, length) = blobs.open(&hash).await.unwrap();
        let mut read = Vec::new();
        file.read_to_end(&mut read).await.unwrap();
        assert_eq!((read.as_slice(), length), (&b"bonjour"[..], 7));
        assert_eq!(blobs.stored().await.unwrap(), std::slice::from_ref(&hash));
        // The same content again: one file.
        let mut again = blobs.create().await.unwrap();
        again.write(b"bonjour").await.unwrap();
        again.commit(&hash).await.unwrap();
        assert_eq!(blobs.stored().await.unwrap(), std::slice::from_ref(&hash));
        assert_eq!(tmp_files(&blobs).await, 0);
        blobs.remove(&hash).await.unwrap();
        blobs.remove(&hash).await.unwrap();
        assert!(blobs.stored().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_abandoned_content_is_erased() {
        let data = tempfile::tempdir().unwrap();
        let blobs = DiskBlobs::prepare(data.path()).unwrap();
        let mut writer = blobs.create().await.unwrap();
        writer.write("moitié".as_bytes()).await.unwrap();
        assert_eq!(tmp_files(&blobs).await, 1);
        drop(writer);
        for _ in 0..100 {
            if tmp_files(&blobs).await == 0 {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("temporary file still there");
    }

    #[test]
    fn a_start_empties_the_temporary_folder() {
        let data = tempfile::tempdir().unwrap();
        let tmp = data.path().join("files").join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("3.part"), b"x").unwrap();
        DiskBlobs::prepare(data.path()).unwrap();
        assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 0);
    }

    /// F255: the disk of the data folder tells its free and total space.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_disk_tells_its_space() {
        let data = tempfile::tempdir().unwrap();
        let blobs = DiskBlobs::prepare(data.path()).unwrap();
        let space = blobs.space().await.unwrap();
        assert!(space.total > 0);
        assert!(space.free <= space.total);
    }
}
