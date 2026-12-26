//! Archive of `yt-dlp` unpacked: its executable and the files it needs. Its
//! signature is checked by then; the bounds hold all the same, and nothing is
//! ever written outside the folder.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, BufReader, Read};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, symlink};
use std::path::{Component, Path};

use zip::ZipArchive;
use zip::result::ZipError;

/// Longest target of a link, in bytes.
const TARGET_BYTES: u64 = 300;

/// What an archive may hold.
#[derive(Debug, Clone, Copy)]
pub(super) struct ArchiveLimits {
    /// Files, folders and links.
    pub(super) entries: usize,
    /// Bytes, once unpacked.
    pub(super) bytes: u64,
}

impl Default for ArchiveLimits {
    fn default() -> Self {
        Self {
            entries: 4_000,
            bytes: 400 << 20,
        }
    }
}

/// Why an archive is not unpacked.
#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    /// Not an archive, or a damaged one.
    #[error("unreadable archive: {0}")]
    Unreadable(#[from] ZipError),
    /// Too many files, or too large.
    #[error("archive too large")]
    TooLarge,
    /// A name or a link that leads out of the folder.
    #[error("archive with a path that leaves its folder")]
    Outside,
    /// The disk, or damaged content.
    #[error("archive not unpacked: {0}")]
    Io(#[from] io::Error),
}

/// Unpacks `archive` into the folder `to`, made here. Everything belongs to
/// this account alone, and is on the disk at the end. After an error, the
/// folder is to be removed. Blocks.
pub(super) fn unpack(archive: &Path, to: &Path, limits: ArchiveLimits) -> Result<(), ArchiveError> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(archive)?))?;
    if zip.len() > limits.entries {
        return Err(ArchiveError::TooLarge);
    }
    make_folder(to)?;
    let mut links = Vec::new();
    let mut left = limits.bytes;
    for index in 0..zip.len() {
        let entry = zip.by_index(index)?;
        let path = to.join(inside(&entry.name()?)?);
        if entry.is_dir() {
            make_folder(&path)?;
            continue;
        }
        path.parent().map_or(Ok(()), make_folder)?;
        if entry.is_symlink() {
            let mut target = String::new();
            entry.take(TARGET_BYTES + 1).read_to_string(&mut target)?;
            if target.len() as u64 > TARGET_BYTES {
                return Err(ArchiveError::TooLarge);
            }
            links.push((inside(&target)?.to_owned(), path));
            continue;
        }
        let executable = entry.unix_mode().is_some_and(|mode| mode & 0o100 != 0);
        let mut file = OpenOptions::new()
            .write(true)
            // Never over a file already unpacked.
            .create_new(true)
            .mode(if executable { 0o700 } else { 0o600 })
            .open(&path)?;
        // The size an archive announces is not believed.
        let written = io::copy(&mut entry.take(left.saturating_add(1)), &mut file)?;
        left = left.checked_sub(written).ok_or(ArchiveError::TooLarge)?;
        file.sync_all()?;
    }
    // Last: no file is ever written through one. From inside, by names that
    // only go down, a link stays inside. That of macOS has none today, but the
    // tool that makes these archives knows how to put some.
    for (target, path) in links {
        symlink(target, path)?;
    }
    Ok(sync_folders(to)?)
}

/// Puts on the disk the names in `folder` and in the folders inside it: those
/// of the files are not there with their content.
fn sync_folders(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        // A link is not a folder.
        if entry.file_type()?.is_dir() {
            sync_folders(&entry.path())?;
        }
    }
    File::open(folder)?.sync_all()
}

/// A name that only goes down, without `..` and not from the root.
fn inside(name: &str) -> Result<&Path, ArchiveError> {
    let path = Path::new(name);
    let mut components = path.components();
    let down = components.all(|component| matches!(component, Component::Normal(_)));
    if down && !name.is_empty() && !name.contains(['\\', '\0']) {
        Ok(path)
    } else {
        Err(ArchiveError::Outside)
    }
}

fn make_folder(path: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)
}

/// Removes a file or a folder; without effect if there is none.
pub(super) fn remove(path: &Path) -> io::Result<()> {
    let removed = match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match removed {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

#[cfg(test)]
mod tests;
