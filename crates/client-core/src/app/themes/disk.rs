//! The imported themes in the client folder (F503, F504): one file each in
//! `themes/`, in the form given by [`file`](super::file). Blocking calls,
//! outside Tokio tasks. Nothing in this folder prevents the launch: a file
//! that cannot be read is listed with its reason, and never erased but by the
//! user; only the leftovers of an interrupted writing are.

use std::io;
use std::path::{Path, PathBuf};

use super::file::{self, MAX_FILE_BYTES};
use super::import::PreparedTheme;
use super::library::{Entry, ImportedId, Library, MAX_IMPORTED, ThemeFault};
use super::source::{Links, SourceError, read_bounded};
use crate::app::backdrop::BackdropPicture;
use crate::app::interface_prefs::ThemeChoice;
use crate::files::{Visibility, write_atomic};

/// Folder of the themes in the client folder.
pub(crate) const FOLDER: &str = "themes";

/// Extension of the file of a theme.
const EXTENSION: &str = "theme";
/// Extension of a file being written ([`write_atomic`]).
const TEMPORARY: &str = "tmp";

/// File of the theme `id`.
pub(crate) fn path(dir: &Path, id: ImportedId) -> PathBuf {
    let name = id.to_hex();
    dir.join(FOLDER).join(name).with_extension(EXTENSION)
}

/// The imported themes, with the image of the chosen one. A missing folder
/// gives none; what is not the file of a theme is left alone.
pub(crate) fn load(dir: &Path, choice: ThemeChoice) -> Library {
    let mut chosen = None;
    let entries = listed(dir, choice).into_iter().enumerate();
    let entries = entries.map(|(rank, id)| {
        if rank >= MAX_IMPORTED {
            return unread(id, ThemeFault::TooMany);
        }
        let (entry, picture) = read(dir, id);
        if choice == ThemeChoice::Imported(id) {
            chosen = picture.map(|picture| (id, picture));
        }
        entry
    });
    let mut library = Library::new(entries.collect());
    if let Some((id, picture)) = chosen {
        library.hold(id, picture);
    }
    for entry in library.entries() {
        if let Err(fault) = entry.content {
            let id = entry.id.to_hex();
            tracing::warn!("imported theme {id} left out: {fault:?}");
        }
    }
    library
}

/// The files of themes in the folder, the chosen one first: it is never one
/// too many.
fn listed(dir: &Path, choice: ThemeChoice) -> Vec<ImportedId> {
    let entries = match std::fs::read_dir(dir.join(FOLDER)) {
        Ok(entries) => entries,
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                tracing::warn!("folder of the imported themes not read: {error}");
            }
            return Vec::new();
        }
    };
    let mut ids = Vec::new();
    for file in entries.filter_map(Result::ok).map(|entry| entry.path()) {
        let id = file.file_stem().and_then(|stem| stem.to_str());
        let Some(id) = id.and_then(ImportedId::from_hex) else {
            continue;
        };
        let extension = file.extension().and_then(|extension| extension.to_str());
        if extension == Some(EXTENSION) {
            ids.push(id);
        } else if extension == Some(TEMPORARY) {
            erase_leftover(&file);
        }
    }
    ids.sort_by_key(|id| (choice != ThemeChoice::Imported(*id), *id));
    ids
}

fn unread(id: ImportedId, fault: ThemeFault) -> Entry {
    Entry {
        id,
        name: None,
        content: Err(fault),
    }
}

/// Reads the theme `id` and its image.
fn read(dir: &Path, id: ImportedId) -> (Entry, Option<BackdropPicture>) {
    match read_bounded(&path(dir, id), MAX_FILE_BYTES, Links::Refused) {
        Ok(bytes) => {
            let (entry, picture) = file::decode(id, &bytes);
            (
                entry,
                picture.map(|bytes| BackdropPicture::new(bytes.into())),
            )
        }
        Err(error) => {
            tracing::warn!("file of an imported theme not read: {error}");
            (unread(id, ThemeFault::Damaged), None)
        }
    }
}

/// Reads the image of the theme `id`, chosen since. `Ok(Err(_))`: its file is
/// gone or damaged. An error of the system (file held by another program) says
/// nothing of the theme, which can be chosen again.
pub(crate) fn read_picture(
    dir: &Path,
    id: ImportedId,
) -> io::Result<Result<BackdropPicture, ThemeFault>> {
    let bytes = match read_bounded(&path(dir, id), MAX_FILE_BYTES, Links::Refused) {
        Ok(bytes) => bytes,
        Err(SourceError::System(error)) if error.kind() != io::ErrorKind::NotFound => {
            return Err(error);
        }
        Err(SourceError::System(_) | SourceError::NotAFile) => {
            return Ok(Err(ThemeFault::Damaged));
        }
    };
    let (entry, picture) = file::decode(id, &bytes);
    let picture = picture.map(|bytes| BackdropPicture::new(bytes.into()));
    let picture = picture.ok_or(ThemeFault::Damaged);
    Ok(entry.content.and(picture))
}

/// Writes a theme, in place of the one of the same name. Refused, the former
/// one stays and nothing of the new one does.
pub(crate) fn save(dir: &Path, theme: &PreparedTheme) -> io::Result<()> {
    let path = path(dir, theme.id());
    let written = write_atomic(&path, &theme.file, Visibility::Default);
    if written.is_err() {
        erase_leftover(&path.with_extension(TEMPORARY));
    }
    written
}

/// Erases a theme; none is not an error.
pub(crate) fn forget(dir: &Path, id: ImportedId) -> io::Result<()> {
    match std::fs::remove_file(path(dir, id)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn erase_leftover(file: &Path) {
    match std::fs::remove_file(file) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => tracing::warn!("half-written theme not erased: {error}"),
    }
}
