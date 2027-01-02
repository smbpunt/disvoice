//! Version of a database file, read without changing it.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags};

use super::UpgradeError;
use crate::storage::StoreError;

/// First bytes of every SQLite file.
const MAGIC: &[u8] = b"SQLite format 3\0";

/// Length of the header up to `user_version` included: a big-endian integer,
/// its last four bytes (<https://www.sqlite.org/fileformat.html>).
const HEADER: usize = 64;

/// `user_version` of this file; `None` if it is absent, empty or not a
/// database. Neither the file nor its WAL is written.
pub(super) fn version_on_disk(path: &Path) -> Result<Option<i64>, StoreError> {
    let unreadable = |source| UpgradeError::Unreadable {
        database: path.to_owned(),
        source,
    };
    let Some(version) = header_version(path).map_err(unreadable)? else {
        return Ok(None);
    };
    // After a clean stop there is no WAL: the file says everything, and SQLite,
    // which would create one, is not needed.
    if std::fs::metadata(wal_of(path)).is_ok_and(|wal| wal.len() > 0) {
        return Ok(Some(version_with_wal(path)?));
    }
    Ok(Some(version))
}

/// What the file alone says.
fn header_version(path: &Path) -> std::io::Result<Option<i64>> {
    let mut header = Vec::with_capacity(HEADER);
    match File::open(path) {
        Ok(file) => file.take(HEADER as u64).read_to_end(&mut header)?,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let version = header.last_chunk().copied().map(i32::from_be_bytes);
    let is_database = header.len() == HEADER && header.starts_with(MAGIC);
    Ok(version.filter(|_| is_database).map(i64::from))
}

/// The last transactions may still be in the WAL alone, after a server that
/// was killed: SQLite reads both, and is kept from merging them.
fn version_with_wal(path: &Path) -> rusqlite::Result<i64> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(path, flags)?;
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    connection.query_row("PRAGMA user_version", [], |row| row.get(0))
}

/// WAL file of a database.
fn wal_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push("-wal");
    name.into()
}
