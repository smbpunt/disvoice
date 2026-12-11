//! Contents in memory, to test the code around the store without a disk.

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use super::blob::{BlobHash, BlobStore, BlobWriter};
use super::quota::DiskSpace;

/// Disk of the tests: 1 GiB, half free.
const TEST_DISK: DiskSpace = DiskSpace {
    free: 1 << 29,
    total: 1 << 30,
};

/// Contents of a test, shared by its writers.
#[derive(Debug, Clone, Default)]
pub(crate) struct MemoryBlobs {
    stored: Arc<Mutex<BTreeMap<BlobHash, Vec<u8>>>>,
}

impl MemoryBlobs {
    /// Stored contents, by hash.
    pub(crate) fn contents(&self) -> BTreeMap<BlobHash, Vec<u8>> {
        self.stored
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl BlobStore for MemoryBlobs {
    type Writer = MemoryWriter;
    type Reader = io::Cursor<Vec<u8>>;

    async fn create(&self) -> io::Result<MemoryWriter> {
        Ok(MemoryWriter {
            stored: Arc::clone(&self.stored),
            bytes: Vec::new(),
        })
    }

    async fn open(&self, hash: &BlobHash) -> io::Result<(io::Cursor<Vec<u8>>, u64)> {
        let bytes = self.contents().get(hash).cloned();
        let bytes = bytes.ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let length = bytes.len() as u64;
        Ok((io::Cursor::new(bytes), length))
    }

    async fn remove(&self, hash: &BlobHash) -> io::Result<()> {
        let mut stored = self.stored.lock().unwrap_or_else(PoisonError::into_inner);
        stored.remove(hash);
        Ok(())
    }

    async fn stored(&self) -> io::Result<Vec<BlobHash>> {
        Ok(self.contents().into_keys().collect())
    }

    async fn space(&self) -> io::Result<DiskSpace> {
        Ok(TEST_DISK)
    }
}

/// Content being written in memory.
#[derive(Debug)]
pub(crate) struct MemoryWriter {
    stored: Arc<Mutex<BTreeMap<BlobHash, Vec<u8>>>>,
    bytes: Vec<u8>,
}

impl BlobWriter for MemoryWriter {
    async fn write(&mut self, chunk: &[u8]) -> io::Result<()> {
        self.bytes.extend_from_slice(chunk);
        Ok(())
    }

    async fn commit(self, hash: &BlobHash) -> io::Result<()> {
        let mut stored = self.stored.lock().unwrap_or_else(PoisonError::into_inner);
        stored.entry(hash.clone()).or_insert(self.bytes);
        Ok(())
    }
}
