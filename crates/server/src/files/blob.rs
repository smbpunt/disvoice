//! Contents stored by their SHA-256, behind a trait defined here, on the
//! consumer side: the disk in production, memory in the tests. A path on
//! the disk is only ever built from a `BlobHash`, never from a received
//! name.

use std::future::Future;
use std::io;

use sha2::{Digest, Sha256};
use tokio::io::AsyncRead;

use super::quota::DiskSpace;

/// SHA-256 of a content: 64 lowercase hexadecimal characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct BlobHash(String);

impl BlobHash {
    /// Hash read from the database or from a file name; `None` for anything
    /// else than 64 lowercase hexadecimal characters.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let valid = text.len() == 64
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        valid.then(|| Self(text.to_owned()))
    }

    /// Hash computed by `hasher`.
    pub(crate) fn finish(hasher: Sha256) -> Self {
        Self(hex::encode(hasher.finalize()))
    }

    /// Hexadecimal form.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// Sub-folder of the content: its two first characters.
    pub(crate) fn shard(&self) -> &str {
        &self.0[..2]
    }
}

/// Contents stored by hash.
pub(crate) trait BlobStore: Send + Sync + 'static {
    /// Content being written.
    type Writer: BlobWriter;
    /// Content being read.
    type Reader: AsyncRead + Send + Unpin + 'static;

    /// Starts a new content, in a temporary place.
    fn create(&self) -> impl Future<Output = io::Result<Self::Writer>> + Send;
    /// Opens a stored content, with its length.
    fn open(&self, hash: &BlobHash)
    -> impl Future<Output = io::Result<(Self::Reader, u64)>> + Send;
    /// Erases a stored content; an absent content is not an error.
    fn remove(&self, hash: &BlobHash) -> impl Future<Output = io::Result<()>> + Send;
    /// Hashes of the stored contents (startup check against the database).
    fn stored(&self) -> impl Future<Output = io::Result<Vec<BlobHash>>> + Send;
    /// Free and total bytes of the disk that carries the contents (F255,
    /// F260); an error when the system does not tell.
    fn space(&self) -> impl Future<Output = io::Result<DiskSpace>> + Send;
}

/// Content being written. Dropped before `commit`, what was written is
/// erased.
pub(crate) trait BlobWriter: Send + 'static {
    /// Appends a chunk.
    fn write(&mut self, chunk: &[u8]) -> impl Future<Output = io::Result<()>> + Send;
    /// Puts the whole content in its place, under its hash. A content already
    /// stored under this hash stays as it is.
    fn commit(self, hash: &BlobHash) -> impl Future<Output = io::Result<()>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_64_lowercase_hex_characters_are_a_hash() {
        let hash = BlobHash::finish(Sha256::new());
        assert_eq!(
            hash.as_str(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(BlobHash::parse(hash.as_str()), Some(hash.clone()));
        assert_eq!(hash.shard(), "e3");
        assert!(BlobHash::parse(&hash.as_str().to_uppercase()).is_none());
        assert!(BlobHash::parse(&hash.as_str()[1..]).is_none());
        assert!(BlobHash::parse(&format!("{}0", hash.as_str())).is_none());
        assert!(BlobHash::parse(&format!("../{}", &hash.as_str()[3..])).is_none());
        assert!(BlobHash::parse("tmp").is_none());
    }
}
