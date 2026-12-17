//! Writing of a download (F243): in the chosen folder only, under the safe
//! form of the received name, made free ("notes (1).pdf"), created anew
//! (never over an existing file), written as the pieces arrive, never
//! beyond the attachment's size. A failed or cancelled download is removed,
//! even one cancelled while its file is being created (outside the Tokio
//! tasks; a client quitting in the middle may leave its partial file). The
//! file is never opened or run afterwards.

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use tokio::io::AsyncWriteExt;

use super::{Incoming, Progress, TransferError};
use crate::files::name::{free_name, safe_file_name};

/// Tries to create a free name, should another program take it in
/// between.
const CREATE_ATTEMPTS: usize = 3;

/// A finished download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Saved {
    /// Name of the file written in the folder.
    pub(crate) name: String,
    /// Where the client wrote it: the only path "Show in folder" (F269)
    /// ever shows, never one made from a received name.
    pub(crate) path: PathBuf,
}

/// Writes `incoming` into `folder` under the safe and free form of
/// `received`; `progress` counts the bytes written.
pub(crate) async fn save(
    folder: PathBuf,
    received: String,
    incoming: Incoming,
    progress: Progress,
) -> Result<Saved, TransferError> {
    // Dropped with the task's output if this future is dropped meanwhile:
    // the file just created is removed all the same.
    let created = tokio::task::spawn_blocking(move || create(&folder, &received))
        .await
        .map_err(|error| TransferError::Disk(io::Error::other(error)))??;
    let Created {
        file,
        mut partial,
        name,
        path,
    } = created;
    let mut file = tokio::fs::File::from_std(file);
    let written = write(&mut file, incoming, &progress).await;
    drop(file);
    match (written, partial.0.take()) {
        (Ok(()), _) => Ok(Saved { name, path }),
        (Err(error), left) => {
            if let Some(path) = left
                && let Err(removal) = tokio::fs::remove_file(&path).await
            {
                tracing::warn!("partial download not removed: {removal}");
            }
            Err(error)
        }
    }
}

/// A download being written: removed if it is dropped before its end
/// (transfer cancelled, session ended).
pub(super) struct Partial(pub(super) Option<PathBuf>);

impl Drop for Partial {
    fn drop(&mut self) {
        let Some(path) = self.0.take() else {
            return;
        };
        let remove = move || {
            if let Err(error) = std::fs::remove_file(&path) {
                tracing::warn!("partial download not removed: {error}");
            }
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => drop(runtime.spawn_blocking(remove)),
            Err(_) => remove(),
        }
    }
}

/// A file just created, removed if dropped. The file is declared first: it
/// is closed before its removal.
struct Created {
    file: File,
    partial: Partial,
    name: String,
    path: PathBuf,
}

/// Creates the new file. Blocking.
fn create(folder: &Path, received: &str) -> Result<Created, TransferError> {
    if !folder.is_dir() {
        return Err(TransferError::NoFolder);
    }
    let safe = safe_file_name(received);
    for _ in 0..CREATE_ATTEMPTS {
        // A link, even a broken one, takes its name.
        let taken = |name: &str| folder.join(name).symlink_metadata().is_ok();
        let name = free_name(&safe, taken).ok_or(TransferError::NoFreeName)?;
        let path = inside(folder, &name)?;
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => {
                let partial = Partial(Some(path.clone()));
                return Ok(Created {
                    file,
                    partial,
                    name,
                    path,
                });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(TransferError::NoFreeName)
}

/// `folder/name`, checked to be directly in `folder`: a safe name has no
/// separator, this only guards against a mistake.
fn inside(folder: &Path, name: &str) -> Result<PathBuf, TransferError> {
    let path = folder.join(name);
    if path.parent() == Some(folder) && path.file_name().is_some_and(|own| own == name) {
        Ok(path)
    } else {
        Err(TransferError::Disk(io::Error::new(
            io::ErrorKind::InvalidInput,
            "name outside the download folder",
        )))
    }
}

pub(super) async fn write(
    file: &mut tokio::fs::File,
    mut incoming: Incoming,
    progress: &Progress,
) -> Result<(), TransferError> {
    let mut received = 0u64;
    while let Some(piece) = incoming.pieces.next().await {
        let piece = piece?;
        received += piece.len() as u64;
        if received > incoming.length {
            break;
        }
        file.write_all(&piece).await?;
        progress.add(piece.len() as u64);
    }
    if received != incoming.length {
        return Err(TransferError::Length {
            received,
            expected: incoming.length,
        });
    }
    file.flush().await?;
    file.sync_all().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::future::Future;

    use futures_util::stream;
    use hyper::body::Bytes;

    use super::*;

    fn incoming(pieces: &[&'static [u8]], length: u64) -> Incoming {
        let pieces: Vec<Result<Bytes, TransferError>> = pieces
            .iter()
            .map(|piece| Ok(Bytes::from_static(piece)))
            .collect();
        Incoming {
            length,
            pieces: stream::iter(pieces).boxed(),
        }
    }

    #[tokio::test]
    async fn a_taken_name_gets_a_number() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.pdf"), b"old").unwrap();
        let progress = Progress::default();
        let saved = save(
            dir.path().to_path_buf(),
            "notes.pdf".into(),
            incoming(&[b"new ", b"notes"], 9),
            progress.clone(),
        )
        .await
        .unwrap();
        assert_eq!(saved.name, "notes (1).pdf");
        assert_eq!(saved.path, dir.path().join("notes (1).pdf"));
        assert_eq!(
            std::fs::read(dir.path().join("notes (1).pdf")).unwrap(),
            b"new notes"
        );
        assert_eq!(std::fs::read(dir.path().join("notes.pdf")).unwrap(), b"old");
        assert_eq!(progress.get(), 9);
    }

    /// A received name is never a path: it lands in the folder, made safe.
    #[tokio::test]
    async fn a_received_path_stays_in_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("downloads");
        std::fs::create_dir(&folder).unwrap();
        let saved = save(
            folder.clone(),
            "../../etc/passwd".into(),
            incoming(&[b"x"], 1),
            Progress::default(),
        )
        .await
        .unwrap();
        assert_eq!(saved.name, "_.._etc_passwd");
        assert!(folder.join("_.._etc_passwd").is_file());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn a_missing_folder_is_refused_and_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("absent");
        let error = save(
            folder.clone(),
            "a.txt".into(),
            incoming(&[b"x"], 1),
            Progress::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(error, TransferError::NoFolder), "{error}");
        assert!(!folder.exists());
    }

    #[tokio::test]
    async fn a_short_download_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let error = save(
            dir.path().to_path_buf(),
            "a.txt".into(),
            incoming(&[b"abc"], 10),
            Progress::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(error, TransferError::Length { .. }), "{error}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// A server sending more than the attachment's size: writing stops
    /// before the excess, and the file is removed.
    #[tokio::test]
    async fn a_long_download_stops_at_its_size_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let progress = Progress::default();
        let endless = stream::repeat_with(|| Ok(Bytes::from_static(&[0; 1024]))).boxed();
        let error = save(
            dir.path().to_path_buf(),
            "a.txt".into(),
            Incoming {
                length: 1024 * 3,
                pieces: endless,
            },
            progress.clone(),
        )
        .await
        .unwrap_err();
        assert!(matches!(error, TransferError::Length { .. }), "{error}");
        assert_eq!(progress.get(), 1024 * 3, "nothing written beyond the size");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// A download dropped while its file is being created leaves nothing.
    #[tokio::test]
    async fn a_download_cancelled_during_its_creation_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        for _ in 0..20 {
            let saving = save(
                dir.path().to_path_buf(),
                "a.txt".into(),
                incoming(&[b"x"], 1),
                Progress::default(),
            );
            let mut saving = Box::pin(saving);
            // First poll: the creation starts on a blocking thread.
            let polled = std::future::poll_fn(|context| {
                std::task::Poll::Ready(saving.as_mut().poll(context))
            });
            assert!(polled.await.is_pending());
            drop(saving);
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::fs::read_dir(dir.path()).unwrap().count() > 0 {
            assert!(std::time::Instant::now() < deadline, "partial file left");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }

    /// A broken link takes its name: the download gets the next one.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_broken_link_takes_its_name() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(dir.path().join("gone"), dir.path().join("a.txt")).unwrap();
        let saved = save(
            dir.path().to_path_buf(),
            "a.txt".into(),
            incoming(&[b"x"], 1),
            Progress::default(),
        )
        .await
        .unwrap();
        assert_eq!(saved.name, "a (1).txt");
        assert!(
            !dir.path().join("gone").exists(),
            "nothing written through the link"
        );
    }
}
