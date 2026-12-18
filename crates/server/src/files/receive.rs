//! Reception of an upload while streaming (F233): each chunk goes to the
//! store as it arrives, its SHA-256 computed on the way and its twelve first
//! bytes kept for its signature (F249, F298); nothing longer than announced is
//! kept, and nothing is ever held whole in memory.

use std::future::Future;
use std::time::Duration;

use futures_util::{Stream, StreamExt};
use sha2::{Digest, Sha256};

use super::blob::{BlobHash, BlobStore, BlobWriter};
use super::signature::{Head, Signature};

/// Why a reception stopped; what was written is erased with the writer.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ReceiveError {
    /// More bytes than announced.
    #[error("body longer than announced")]
    TooLong,
    /// The body ended before the announced size.
    #[error("body shorter than announced")]
    TooShort,
    /// No byte during the body delay.
    #[error("body silent")]
    Silent,
    /// The session closed, or the upload was cancelled.
    #[error("transfer stopped")]
    Stopped,
    /// The connection failed while reading.
    #[error("body unreadable: {0}")]
    Body(String),
    /// Writing to the store failed.
    #[error("store: {0}")]
    Store(#[from] std::io::Error),
}

/// Receives exactly `size` bytes of `body` into a new content of `store`,
/// each chunk awaited at most `delay`, until `stop` resolves. Returns the
/// content, not yet committed, its hash and its signature.
pub(crate) async fn receive<B, S, D, E>(
    store: &B,
    mut body: S,
    size: u64,
    stop: impl Future<Output = ()>,
    delay: Duration,
) -> Result<(B::Writer, BlobHash, Signature), ReceiveError>
where
    B: BlobStore,
    S: Stream<Item = Result<D, E>> + Unpin,
    D: AsRef<[u8]>,
    E: std::fmt::Display,
{
    let mut writer = store.create().await?;
    let mut hasher = Sha256::new();
    let mut head = Head::default();
    let mut received: u64 = 0;
    tokio::pin!(stop);
    loop {
        let next = tokio::select! {
            next = tokio::time::timeout(delay, body.next()) => next,
            () = &mut stop => return Err(ReceiveError::Stopped),
        };
        let chunk = match next {
            Err(_) => return Err(ReceiveError::Silent),
            Ok(None) => break,
            Ok(Some(Err(error))) => return Err(ReceiveError::Body(error.to_string())),
            Ok(Some(Ok(chunk))) => chunk,
        };
        let bytes = chunk.as_ref();
        received = received.saturating_add(bytes.len() as u64);
        if received > size {
            return Err(ReceiveError::TooLong);
        }
        hasher.update(bytes);
        head.take(bytes);
        writer.write(bytes).await?;
    }
    if received != size {
        return Err(ReceiveError::TooShort);
    }
    Ok((writer, BlobHash::finish(hasher), head.signature()))
}

#[cfg(test)]
mod tests {
    use futures_util::stream;

    use super::*;
    use crate::files::memory::MemoryBlobs;

    const DELAY: Duration = Duration::from_secs(30);

    fn chunks(parts: &[&'static [u8]]) -> impl Stream<Item = Result<&'static [u8], String>> {
        stream::iter(parts.iter().map(|part| Ok(*part)).collect::<Vec<_>>())
    }

    fn hash_of(bytes: &[u8]) -> BlobHash {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        BlobHash::finish(hasher)
    }

    #[tokio::test]
    async fn the_announced_size_is_received_and_hashed() {
        let blobs = MemoryBlobs::default();
        let body = chunks(&[b"bon", b"jour"]);
        let (writer, hash, signature) = receive(&blobs, body, 7, std::future::pending(), DELAY)
            .await
            .unwrap();
        assert_eq!(hash, hash_of(b"bonjour"));
        assert_eq!(signature, Signature::Other);
        assert!(blobs.contents().is_empty(), "nothing before the commit");
        writer.commit(&hash).await.unwrap();
        assert_eq!(blobs.contents().get(&hash).unwrap(), b"bonjour");
    }

    #[tokio::test]
    async fn a_gif_is_recognized_by_its_six_first_bytes() {
        let blobs = MemoryBlobs::default();
        let body = chunks(&[b"GIF", b"89a", b"..."]);
        let (_, _, signature) = receive(&blobs, body, 9, std::future::pending(), DELAY)
            .await
            .unwrap();
        assert_eq!(signature, Signature::Gif);
    }

    /// One byte above or below the announced size: refused, nothing stored.
    #[tokio::test]
    async fn one_byte_more_or_less_is_refused() {
        let blobs = MemoryBlobs::default();
        let long = receive(
            &blobs,
            chunks(&[b"bon", b"jour"]),
            6,
            std::future::pending(),
            DELAY,
        );
        assert!(matches!(long.await, Err(ReceiveError::TooLong)));
        let short = receive(
            &blobs,
            chunks(&[b"bon", b"jour"]),
            8,
            std::future::pending(),
            DELAY,
        );
        assert!(matches!(short.await, Err(ReceiveError::TooShort)));
        assert!(blobs.contents().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_body_is_cut_after_the_delay() {
        let blobs = MemoryBlobs::default();
        let silent = stream::pending::<Result<&'static [u8], String>>();
        let result = receive(&blobs, silent, 3, std::future::pending(), DELAY).await;
        assert!(matches!(result, Err(ReceiveError::Silent)));
    }

    #[tokio::test]
    async fn a_stop_cuts_the_reception() {
        let blobs = MemoryBlobs::default();
        let silent = stream::pending::<Result<&'static [u8], String>>();
        let result = receive(&blobs, silent, 3, std::future::ready(()), DELAY).await;
        assert!(matches!(result, Err(ReceiveError::Stopped)));
        let failing = stream::iter([Err::<&'static [u8], _>("reset".to_owned())]);
        let result = receive(&blobs, failing, 3, std::future::pending(), DELAY).await;
        assert!(matches!(result, Err(ReceiveError::Body(_))));
    }
}
