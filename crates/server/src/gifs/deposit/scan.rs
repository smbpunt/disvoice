//! The walk of the drop folder (F274): its regular files and those of its
//! sub-folders. Symbolic links are not followed, hidden entries are left
//! out. Blocking: run by `spawn_blocking`.

use std::io;
use std::path::{Path, PathBuf};

use super::rules::{Found, is_hidden};

/// Regular files under `root`, created if missing, sorted by path. An
/// unreadable sub-folder is skipped; an unreadable `root` is an error.
pub(crate) fn scan(root: &Path) -> io::Result<Vec<Found>> {
    std::fs::create_dir_all(root)?;
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        let entries = match std::fs::read_dir(root.join(&folder)) {
            Ok(entries) => entries,
            Err(error) if folder.as_os_str().is_empty() => return Err(error),
            Err(error) => {
                tracing::debug!("GIF drop folder: {} skipped: {error}", folder.display());
                continue;
            }
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if is_hidden(&name) {
                continue;
            }
            // `DirEntry` does not follow symbolic links: a link is neither a
            // folder nor a file here, and is left out.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let relative = folder.join(&name);
            if kind.is_dir() {
                folders.push(relative);
            } else if kind.is_file()
                && let Ok(metadata) = entry.metadata()
            {
                found.push(Found {
                    relative,
                    size: metadata.len(),
                    modified: metadata.modified().ok(),
                });
            }
        }
    }
    found.sort_by(|a, b| a.relative.cmp(&b.relative));
    Ok(found)
}
