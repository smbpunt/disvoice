//! Reading of a file that comes from a stranger: only a regular file, and
//! only as many bytes as it may have.

use std::fs::File;
use std::io::{self, Read as _};
use std::path::Path;

/// Why a file is not read.
#[derive(Debug, thiserror::Error)]
pub(super) enum SourceError {
    /// A folder, a named pipe, a device, or a link that is refused.
    #[error("not a regular file")]
    NotAFile,
    /// The system refuses.
    #[error(transparent)]
    System(#[from] io::Error),
}

/// What to do of a symbolic link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Links {
    /// Followed: the user pointed at it.
    Followed,
    /// Refused: it would lead out of the folder.
    Refused,
}

/// Reads the file, `max` bytes at most, and one more if it is heavier: the
/// length says so, without reading the rest, even of a file that grows. A
/// folder, a named pipe or a device is refused before being opened: a pipe
/// would never end.
pub(super) fn read_bounded(path: &Path, max: u64, links: Links) -> Result<Vec<u8>, SourceError> {
    let kind = match links {
        Links::Followed => std::fs::metadata(path)?,
        Links::Refused => std::fs::symlink_metadata(path)?,
    };
    if !kind.is_file() {
        return Err(SourceError::NotAFile);
    }
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(SourceError::NotAFile);
    }
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok(bytes)
}
