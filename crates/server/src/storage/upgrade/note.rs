//! Note of the migrations under way, beside the copies: the copy made before
//! them, and the state they left the database in. Without it, a server that
//! fails or is killed, and restarts again and again, would make a copy each
//! time and push the good ones out.

use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use rusqlite::Connection;

use crate::files::write_private;

/// Name of the note; absent once the migrations are all applied.
pub(super) const UNDER_WAY: &str = "migration-under-way.txt";

/// State of a database: the date of its file, once it holds all that was
/// written. A migration that fails changes nothing in it, any other write does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct State(String);

impl State {
    /// `None` if the state cannot be known.
    pub(super) fn of(connection: &Connection, database: &Path) -> Option<Self> {
        let checkpoint = "PRAGMA wal_checkpoint(TRUNCATE)";
        let blocked = connection.query_row(checkpoint, [], |row| row.get::<_, bool>(0));
        if !matches!(blocked, Ok(false)) {
            return None;
        }
        let modified = std::fs::metadata(database).ok()?.modified().ok()?;
        let since = modified.duration_since(UNIX_EPOCH).ok()?;
        Some(Self(since.as_nanos().to_string()))
    }
}

/// Name of the copy made before the migrations under way, if nothing else wrote
/// in the database since.
pub(super) fn noted_copy(folder: &Path, state: &State) -> Option<String> {
    let note = std::fs::read_to_string(folder.join(UNDER_WAY)).ok()?;
    let (copy, noted) = note.split_once('\n')?;
    (noted == state.0).then(|| copy.to_owned())
}

/// Notes this copy, and the state of the database; without a state, the note
/// could not be trusted and goes away.
pub(super) fn note(folder: &Path, copy: &str, state: Option<&State>) -> io::Result<()> {
    match state {
        Some(State(state)) => {
            let note = format!("{copy}\n{state}");
            write_private(&folder.join(UNDER_WAY), note.as_bytes())
        }
        None => forget(folder),
    }
}

/// Deletes the note.
pub(super) fn forget(folder: &Path) -> io::Result<()> {
    super::copies::remove_if_present(&folder.join(UNDER_WAY))
}
