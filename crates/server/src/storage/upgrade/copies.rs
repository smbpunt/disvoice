//! Copies of the database made before its migrations (F631), in the folder of
//! the other backups but out of their rotation: three are kept.

use std::fmt;
use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use disvoice_protocol::Timestamp;
use rusqlite::Connection;

use super::note::{State, note, noted_copy};
use super::version::version_on_disk;
use crate::files::{disk_space, write_private};
use crate::provisioning::{file_names, free_path, moment};
use crate::storage::StoreError;

/// Number of copies kept.
pub(super) const KEPT_COPIES: usize = 3;

/// Name of a copy: `before-migration-<moment>-v<version>.sqlite`.
const PREFIX: &str = "before-migration-";
const VERSION: &str = "-v";
const SUFFIX: &str = ".sqlite";

/// Name of a copy being written: never taken for a finished one.
pub(super) const UNFINISHED: &str = "before-migration.partial";

/// Name of the copy of a database in `version` made at `now`.
pub(super) fn copy_name(now: Timestamp, sequence: u32, version: i64) -> String {
    format!(
        "{PREFIX}{}{VERSION}{version}{SUFFIX}",
        moment(now, sequence)
    )
}

/// A finished copy, as its name tells it. The order is the one of the dates, not
/// of the versions: an older copy may have been put back meanwhile.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Copy {
    moment: String,
    version: i64,
    name: String,
}

impl Copy {
    /// `None` for any other file.
    fn parse(name: String) -> Option<Self> {
        let rest = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;
        let (moment, version) = rest.rsplit_once(VERSION)?;
        Some(Self {
            moment: moment.to_owned(),
            version: version.parse().ok()?,
            name,
        })
    }

    /// Path of this copy, if the file is still a database in its version.
    fn usable(&self, folder: &Path) -> Option<PathBuf> {
        let path = folder.join(&self.name);
        let version = version_on_disk(&path).ok().flatten();
        (version == Some(self.version)).then_some(path)
    }
}

/// Finished copies of a folder, the most recent first.
fn copies(folder: &Path) -> io::Result<Vec<Copy>> {
    let names = file_names(folder)?;
    let mut copies: Vec<Copy> = names.into_iter().filter_map(Copy::parse).collect();
    copies.sort_by(|a, b| b.cmp(a));
    Ok(copies)
}

/// Most recent copy that a server which knows versions up to `known` can open.
pub(super) fn latest_copy(folder: &Path, known: i64) -> Option<PathBuf> {
    let copies = copies(folder).ok()?;
    let mut compatible = copies.iter().filter(|copy| copy.version <= known);
    compatible.find_map(|copy| copy.usable(folder))
}

/// Space that a copy needs, and the one left when it is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    needed: u64,
    free: Option<u64>,
}

impl Room {
    fn of(needed: u64, folder: &Path) -> Self {
        // A disk that says it has no size does not know it.
        let space = disk_space(folder).ok().filter(|space| space.total > 0);
        let free = space.map(|space| space.free);
        Self { needed, free }
    }

    fn is_short(self) -> bool {
        self.free.is_some_and(|free| free < self.needed)
    }
}

impl fmt::Display for Room {
    /// Rounded up for what is needed, down for what is left.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const MIB: u64 = 1024 * 1024;
        write!(f, "{} MiB", self.needed.div_ceil(MIB))?;
        match self.free {
            Some(free) => write!(f, " ({} MiB free)", free / MIB),
            None => Ok(()),
        }
    }
}

/// Copy that could not be made: nothing of it is left.
#[derive(Debug)]
pub(super) struct CopyFailure {
    pub(super) reason: String,
    pub(super) room: Room,
}

/// What failed in a copy.
#[derive(Debug, thiserror::Error)]
enum CopyError {
    /// Folder or file.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// Database.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Makes sure that `folder` holds a copy of the database from before its
/// migrations, and returns its name: the one of a previous start that did not
/// end them, or a new one. The database is now in `version`.
pub(super) fn before_migration(
    (connection, database): (&Connection, &Path),
    folder: &Path,
    version: i64,
    now: Timestamp,
) -> Result<String, CopyFailure> {
    let started = Instant::now();
    let state = State::of(connection, database);
    let noted = state.as_ref().and_then(|state| noted_copy(folder, state));
    let noted = noted.and_then(Copy::parse);
    if let Some(copy) = noted.filter(|copy| copy.usable(folder).is_some()) {
        let name = copy.name;
        tracing::info!("migrations started again: the database is already copied, {name}");
        return Ok(name);
    }
    // Failing that, the whole file, free pages included.
    let needed = size(connection)
        .unwrap_or_else(|_| std::fs::metadata(database).map_or(0, |file| file.len()));
    let name = |sequence| copy_name(now, sequence, version);
    tracing::info!("copying the database before its migrations");
    let copy = make(connection, folder, (needed, state), name).map_err(|error| CopyFailure {
        reason: error.to_string(),
        room: Room::of(needed, folder),
    })?;
    tracing::info!(
        "database in version {version} copied before migration into {} in {} ms",
        folder.join(&copy).display(),
        started.elapsed().as_millis()
    );
    prune(folder, &copy);
    Ok(copy)
}

/// Size of a copy of this database, without its free pages.
fn size(connection: &Connection) -> rusqlite::Result<u64> {
    let read = |pragma: &str| connection.query_row(pragma, [], |row| row.get::<_, u32>(0));
    let used = read("PRAGMA page_count")?.saturating_sub(read("PRAGMA freelist_count")?);
    Ok(u64::from(used).saturating_mul(u64::from(read("PRAGMA page_size")?)))
}

/// Writes a new copy under a temporary name, and gives it its own only once it
/// is whole and on the disk; returns this name.
fn make(
    connection: &Connection,
    folder: &Path,
    (needed, state): (u64, Option<State>),
    name: impl Fn(u32) -> String,
) -> Result<String, CopyError> {
    std::fs::create_dir_all(folder)?;
    let unfinished = folder.join(UNFINISHED);
    // Left by a start that was cut: its space may be needed.
    remove_if_present(&unfinished)?;
    if Room::of(needed, folder).is_short() {
        return Err(io::Error::from(io::ErrorKind::StorageFull).into());
    }
    let named = write(connection, &unfinished).and_then(|()| {
        let path = free_path(folder, name)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // Before the copy has its name: a folder where nothing can be noted
        // would get one more copy at each start.
        note(folder, &name, state.as_ref())?;
        std::fs::rename(&unfinished, &path)?;
        sync_folder(folder)?;
        Ok(name.into_owned())
    });
    if named.is_err()
        && let Err(error) = remove_if_present(&unfinished)
    {
        let unfinished = unfinished.display();
        tracing::warn!("unfinished copy {unfinished} not deleted: {error}");
    }
    named
}

/// Writes the whole copy at `path`, readable by the server only, down to the
/// disk.
fn write(connection: &Connection, path: &Path) -> Result<(), CopyError> {
    // SQLite would make it readable by everyone; it accepts an empty file.
    write_private(path, &[])?;
    copy_into(connection, path)?;
    OpenOptions::new().write(true).open(path)?.sync_all()?;
    Ok(())
}

/// Copies a whole database into a new or empty file, in one statement:
/// consistent, with what only its WAL holds.
pub(in crate::storage) fn copy_into(
    connection: &Connection,
    path: &Path,
) -> Result<(), StoreError> {
    let target = path
        .to_str()
        .ok_or_else(|| StoreError::Corrupt(format!("non-UTF-8 path: {}", path.display())))?;
    connection.execute("VACUUM INTO ?1", [target])?;
    Ok(())
}

/// Deletes the copies beyond those kept, never the one just made, even if the
/// clock went back. A failure only leaves one copy too many.
fn prune(folder: &Path, made: &str) {
    let copies = match copies(folder) {
        Ok(copies) => copies,
        Err(error) => {
            tracing::warn!("old copies of {} not listed: {error}", folder.display());
            return;
        }
    };
    let others = copies.into_iter().filter(|copy| copy.name != made);
    for stale in others.skip(KEPT_COPIES - 1) {
        let path = folder.join(stale.name);
        match std::fs::remove_file(&path) {
            Ok(()) => tracing::info!("old copy before migration deleted: {}", path.display()),
            Err(error) => tracing::warn!("old copy {} not deleted: {error}", path.display()),
        }
    }
}

pub(super) fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Makes a rename in `folder` durable before the database is migrated. Unix
/// only: the standard library cannot open a folder on Windows.
fn sync_folder(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    std::fs::File::open(folder)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_says_what_is_needed_and_left() {
        let mib = 1024 * 1024;
        let room = |needed, free| Room { needed, free };
        let short = room(5 * mib + 1, Some(3 * mib - 1));
        assert!(short.is_short());
        assert_eq!(short.to_string(), "6 MiB (2 MiB free)");
        assert!(!room(mib, Some(mib)).is_short());
        assert!(!room(mib, None).is_short());
        assert_eq!(room(mib, None).to_string(), "1 MiB");
    }

    /// Too little room: refused before anything is written.
    #[test]
    fn a_copy_without_room_is_not_started() {
        let folder = tempfile::tempdir().unwrap();
        let connection = Connection::open_in_memory().unwrap();
        let made = make(&connection, folder.path(), (u64::MAX, None), |_| {
            "copy".to_owned()
        });
        // Outside Unix, the room left is unknown.
        if cfg!(unix) {
            let full = |error: &io::Error| error.kind() == io::ErrorKind::StorageFull;
            assert!(matches!(&made, Err(CopyError::Io(error)) if full(error)));
            assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
        }
    }
}
