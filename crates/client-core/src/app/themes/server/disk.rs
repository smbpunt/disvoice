//! The copies of the servers' themes in the client folder (F509): one file
//! each in `server-themes/`, named after the address, in the form given by
//! [`file`](super::file). Blocking calls, outside Tokio tasks. At launch,
//! every file that is not the valid copy of a listed server is erased: it is
//! asked again at the next connection.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use disvoice_protocol::ThemeId;

use super::super::source::{Links, SourceError, read_bounded};
use super::ServerCopy;
use super::file::{self, Kept, MAX_FILE_BYTES};
use crate::address::ServerAddress;
use crate::app::backdrop::BackdropPicture;
use crate::app::server_photos::disk::file_name;
use crate::files::{Visibility, write_atomic};

/// Folder of the copies in the client folder.
pub(crate) const FOLDER: &str = "server-themes";

/// Extension of the file of a copy.
const EXTENSION: &str = "theme";

/// A change of the copies on the disk.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DiskChange {
    /// Write this copy, with its image if it is at hand, in place of the
    /// former one of the server at this address.
    Save(ServerAddress, ServerCopy, Option<BackdropPicture>),
    /// Erase the copy of the server at this address.
    Forget(ServerAddress),
}

/// The image of a copy is not in its file any more: the file is gone,
/// damaged, or that of another theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ImageLost;

/// File of the copy of the server at `address`.
pub(crate) fn path(dir: &Path, address: &ServerAddress) -> PathBuf {
    let name = file_name(address);
    dir.join(FOLDER).join(name).with_extension(EXTENSION)
}

/// The copies of the servers of `listed`, without their images: no server is
/// on screen at launch.
pub(crate) fn load(dir: &Path, listed: &[ServerAddress]) -> HashMap<ServerAddress, ServerCopy> {
    let entries = match std::fs::read_dir(dir.join(FOLDER)) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                tracing::warn!("folder of the servers' themes not read: {error}");
            }
            return HashMap::new();
        }
    };
    let mut copies = HashMap::new();
    for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
        match read(&path) {
            Ok(Some(kept)) if listed.contains(&kept.address) && is_of(dir, &kept, &path) => {
                copies.insert(kept.address, kept.copy);
            }
            Ok(_) => erase(&path),
            // Held by another program: nothing is said of the copy.
            Err(error) => tracing::warn!("copy of a server's theme not read: {error}"),
        }
    }
    copies
}

fn is_of(dir: &Path, kept: &Kept, file: &Path) -> bool {
    path(dir, &kept.address) == file
}

/// What the file holds; `Ok(None)` if it is gone or is not a valid copy.
fn read(path: &Path) -> io::Result<Option<Kept>> {
    match read_bounded(path, MAX_FILE_BYTES, Links::Refused) {
        Ok(bytes) => Ok(file::decode(&bytes)),
        Err(SourceError::System(error)) if error.kind() != io::ErrorKind::NotFound => Err(error),
        Err(SourceError::System(_) | SourceError::NotAFile) => Ok(None),
    }
}

/// Reads again the image of the theme `id` of the server at `address`, whose
/// copy is checked like at launch. An error of the system says nothing of it.
pub(crate) fn read_picture(
    dir: &Path,
    address: &ServerAddress,
    id: ThemeId,
) -> io::Result<Result<BackdropPicture, ImageLost>> {
    let kept = read(&path(dir, address))?;
    let kept = kept.filter(|kept| kept.address == *address && kept.copy.id() == id);
    Ok(kept.and_then(|kept| kept.picture).ok_or(ImageLost))
}

/// Applies a change.
pub(crate) fn apply(dir: &Path, change: &DiskChange) -> io::Result<()> {
    match change {
        DiskChange::Save(address, copy, picture) => {
            let bytes = file::encode(address, copy, picture.as_ref())?;
            write_atomic(&path(dir, address), &bytes, Visibility::Default)
        }
        DiskChange::Forget(address) => match std::fs::remove_file(path(dir, address)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        },
    }
}

fn erase(file: &Path) {
    if let Err(error) = std::fs::remove_file(file) {
        tracing::warn!("stale copy of a server's theme not erased: {error}");
    }
}
