//! "Save as" of the viewer (F242): the path the user chose in the
//! system's dialog is taken as it is, an existing file there replaced (the
//! dialog asked). The bytes go to a new hidden file of the same folder,
//! renamed over the chosen path once complete: a failed or cancelled save
//! leaves the former file untouched and no partial file.

use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};

use super::save::{Partial, write};
use super::{Incoming, Progress, Saved, TransferError};

/// Tries at a free temporary name.
const TEMPORARY_ATTEMPTS: u32 = 8;

/// Writes `incoming` to `folder/name`, replacing what is there.
pub(crate) async fn replace(
    folder: PathBuf,
    name: String,
    incoming: Incoming,
    progress: Progress,
) -> Result<Saved, TransferError> {
    let target = folder.join(&name);
    let own_name = target.file_name().is_some_and(|own| *own == *name);
    if target.parent() != Some(folder.as_path()) || !own_name {
        return Err(TransferError::Disk(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a file of the folder",
        )));
    }
    // `partial` removes the temporary file if this future is dropped
    // (cancelled) or fails before the rename went through.
    let (file, mut partial) = tokio::task::spawn_blocking(move || temporary(&folder, &name))
        .await
        .map_err(|error| TransferError::Disk(io::Error::other(error)))??;
    let mut file = tokio::fs::File::from_std(file);
    let written = write(&mut file, incoming, &progress).await;
    drop(file);
    if let Err(error) = written {
        discard(&mut partial).await;
        return Err(error);
    }
    let Some(temporary) = partial.0.clone() else {
        return Err(TransferError::Disk(io::Error::other("temporary file lost")));
    };
    if let Err(error) = tokio::fs::rename(&temporary, &target).await {
        discard(&mut partial).await;
        return Err(error.into());
    }
    partial.0 = None;
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Saved { name, path: target })
}

/// Longest file name most systems take, in bytes (`NAME_MAX`).
const NAME_MAX: usize = 255;
/// Bytes of the chosen name kept in the temporary one, leaving room for
/// the dot, the attempt and `.part`.
const KEPT_OF_NAME: usize = NAME_MAX - 16;

/// `.name.N.part`, the name cut at a character boundary so that the
/// whole stays under [`NAME_MAX`] even for a chosen name near it.
fn temporary_name(name: &str, attempt: u32) -> String {
    let mut end = name.len().min(KEPT_OF_NAME);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!(".{}.{attempt}.part", &name[..end])
}

/// The temporary file of a failed save, removed before telling it.
async fn discard(partial: &mut Partial) {
    if let Some(path) = partial.0.take()
        && let Err(removal) = tokio::fs::remove_file(&path).await
    {
        tracing::warn!("partial save not removed: {removal}");
    }
}

/// A new hidden file beside the target, removed if dropped. Blocking.
fn temporary(folder: &Path, name: &str) -> Result<(std::fs::File, Partial), TransferError> {
    if !folder.is_dir() {
        return Err(TransferError::NoFolder);
    }
    for attempt in 0..TEMPORARY_ATTEMPTS {
        let path = folder.join(temporary_name(name, attempt));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, Partial(Some(path)))),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(TransferError::NoFreeName)
}

#[cfg(test)]
mod tests {
    use futures_util::{StreamExt as _, stream};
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

    /// The user confirmed "Replace": the file is replaced, nothing else
    /// is left in the folder.
    #[tokio::test]
    async fn an_existing_file_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("photo.png"), b"old").unwrap();
        let saved = replace(
            dir.path().to_path_buf(),
            "photo.png".into(),
            incoming(&[b"new ", b"photo"], 9),
            Progress::default(),
        )
        .await
        .unwrap();
        assert_eq!(saved.name, "photo.png");
        assert_eq!(saved.path, dir.path().join("photo.png"));
        assert_eq!(
            std::fs::read(dir.path().join("photo.png")).unwrap(),
            b"new photo"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// A save cut short keeps the former file and leaves no partial one.
    #[tokio::test]
    async fn a_short_save_keeps_the_former_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("photo.png"), b"old").unwrap();
        let error = replace(
            dir.path().to_path_buf(),
            "photo.png".into(),
            incoming(&[b"ne"], 9),
            Progress::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(error, TransferError::Length { .. }), "{error}");
        assert_eq!(std::fs::read(dir.path().join("photo.png")).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// Only a file directly in the folder is written: never its parent,
    /// a sub-folder or the folder itself.
    #[tokio::test]
    async fn a_name_outside_the_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["..", "inner/photo.png", ""] {
            let error = replace(
                dir.path().to_path_buf(),
                name.into(),
                incoming(&[b"x"], 1),
                Progress::default(),
            )
            .await
            .unwrap_err();
            assert!(matches!(error, TransferError::Disk(_)), "{name}: {error}");
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// A chosen name of 255 bytes (the most a system takes): its
    /// temporary file still has a valid name, and the save goes through.
    #[tokio::test]
    async fn a_name_near_the_longest_is_saved() {
        let name = format!("{}é.png", "a".repeat(NAME_MAX - 6));
        assert_eq!(name.len(), NAME_MAX);
        for attempt in [0, TEMPORARY_ATTEMPTS - 1] {
            assert!(temporary_name(&name, attempt).len() <= NAME_MAX);
        }
        let dir = tempfile::tempdir().unwrap();
        let saved = replace(
            dir.path().to_path_buf(),
            name.clone(),
            incoming(&[b"photo"], 5),
            Progress::default(),
        )
        .await
        .unwrap();
        assert_eq!(saved.name, name);
        assert_eq!(std::fs::read(dir.path().join(&name)).unwrap(), b"photo");
    }
}
