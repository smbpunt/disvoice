//! Body of an upload: pieces of 256 KiB read from the disk as the
//! connection takes them (never the whole file in memory), or cut from
//! bytes already in memory; each piece counted in the progress when it is
//! handed over.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use futures_util::stream::{self, BoxStream, StreamExt};
use http_body_util::StreamBody;
use http_body_util::combinators::UnsyncBoxBody;
use hyper::body::{Bytes, Frame};
use tokio::io::AsyncReadExt;

use super::{Content, PIECE_BYTES, Progress};

/// Body sent by `hyper`.
pub(super) type UploadBody = UnsyncBoxBody<Bytes, io::Error>;

/// Body of `content`, counted in `progress`.
pub(super) fn upload_body(content: Content, progress: Progress) -> UploadBody {
    let pieces = match content {
        Content::Disk { path, size } => disk_pieces(path, size),
        Content::Memory(bytes) => memory_pieces(bytes),
    };
    let frames = pieces.map(move |piece| {
        piece.map(|bytes| {
            progress.add(bytes.len() as u64);
            Frame::data(bytes)
        })
    });
    UnsyncBoxBody::new(StreamBody::new(frames))
}

/// Reading of a file on the disk.
struct Reading {
    path: PathBuf,
    file: Option<tokio::fs::File>,
    /// Bytes still to send.
    left: u64,
}

/// Exactly `size` bytes of the file, by pieces; a file whose size is no
/// longer `size` (checked when opened, and by the end of the reading)
/// fails.
fn disk_pieces(path: PathBuf, size: u64) -> BoxStream<'static, io::Result<Bytes>> {
    let reading = Reading {
        path,
        file: None,
        left: size,
    };
    stream::try_unfold(reading, |mut reading| async move {
        if reading.left == 0 {
            return Ok(None);
        }
        let file = match reading.file.as_mut() {
            Some(file) => file,
            None => reading
                .file
                .insert(open_unchanged(&reading.path, reading.left).await?),
        };
        let wanted = reading.left.min(PIECE_BYTES as u64) as usize;
        let mut buffer = vec![0; wanted];
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            return Err(changed());
        }
        buffer.truncate(read);
        reading.left -= read as u64;
        if reading.left == 0 && file.read(&mut [0; 1]).await? != 0 {
            return Err(changed());
        }
        Ok(Some((Bytes::from(buffer), reading)))
    })
    .boxed()
}

/// `body` with a pause before each piece (tests: an upload caught in the
/// middle).
#[cfg(test)]
pub(super) fn paced(body: UploadBody, pace: std::time::Duration) -> UploadBody {
    use http_body_util::BodyStream;
    let frames = BodyStream::new(body).then(move |frame| async move {
        tokio::time::sleep(pace).await;
        frame
    });
    UnsyncBoxBody::new(StreamBody::new(frames))
}

/// The file opened, if it still has the size measured when attached.
async fn open_unchanged(path: &PathBuf, size: u64) -> io::Result<tokio::fs::File> {
    let file = tokio::fs::File::open(path).await?;
    if file.metadata().await?.len() != size {
        return Err(changed());
    }
    Ok(file)
}

/// The file to send changed since it was attached: told apart by
/// [`super::TransferError::Changed`].
pub(super) fn changed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, ChangedFile)
}

/// Marker of [`changed`].
#[derive(Debug, thiserror::Error)]
#[error("file changed since it was attached")]
pub(super) struct ChangedFile;

/// Pieces of bytes in memory, without copying them.
fn memory_pieces(bytes: Arc<[u8]>) -> BoxStream<'static, io::Result<Bytes>> {
    let all = Bytes::from_owner(bytes);
    let starts = (0..all.len()).step_by(PIECE_BYTES);
    stream::iter(starts.map(move |start| {
        let end = (start + PIECE_BYTES).min(all.len());
        Ok(all.slice(start..end))
    }))
    .boxed()
}

#[cfg(test)]
mod tests {
    use http_body_util::BodyExt;

    use super::*;

    async fn collect(content: Content) -> (io::Result<Vec<u8>>, Progress) {
        let progress = Progress::default();
        let mut body = upload_body(content, progress.clone());
        let mut bytes = Vec::new();
        while let Some(frame) = body.frame().await {
            match frame {
                Ok(frame) => bytes.extend_from_slice(frame.data_ref().map_or(&[][..], |d| d)),
                Err(error) => return (Err(error), progress),
            }
        }
        (Ok(bytes), progress)
    }

    #[tokio::test]
    async fn a_file_is_read_by_pieces_up_to_its_announced_size() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.bin");
        let data: Vec<u8> = (0..(PIECE_BYTES * 2 + 10)).map(|i| i as u8).collect();
        std::fs::write(&path, &data).unwrap();
        let size = data.len() as u64;
        let (sent, progress) = collect(Content::Disk {
            path: path.clone(),
            size,
        })
        .await;
        assert_eq!(sent.unwrap(), data);
        assert_eq!(progress.get(), size);
    }

    fn is_changed(error: &io::Error) -> bool {
        error
            .get_ref()
            .is_some_and(|inner| inner.is::<ChangedFile>())
    }

    #[tokio::test]
    async fn a_file_grown_since_it_was_attached_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("grown.bin");
        std::fs::write(&path, b"abcdef").unwrap();
        let (sent, progress) = collect(Content::Disk { path, size: 5 }).await;
        assert!(sent.as_ref().is_err_and(is_changed), "{sent:?}");
        assert_eq!(progress.get(), 0, "nothing sent");
    }

    #[tokio::test]
    async fn a_file_shrunk_since_it_was_attached_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("small.bin");
        std::fs::write(&path, b"abc").unwrap();
        let (sent, _) = collect(Content::Disk { path, size: 10 }).await;
        assert!(sent.as_ref().is_err_and(is_changed), "{sent:?}");
    }

    #[tokio::test]
    async fn memory_is_cut_in_pieces() {
        let data: Arc<[u8]> = vec![7u8; PIECE_BYTES + 1].into();
        let (sent, progress) = collect(Content::Memory(Arc::clone(&data))).await;
        assert_eq!(sent.unwrap(), &data[..]);
        assert_eq!(progress.get(), data.len() as u64);
    }
}
