//! SQLite implementation of the storage traits.

mod avatars;
mod chat;
mod conversations;
mod files;
mod gifs;
mod layout;
mod layout_edit;
mod link_previews;
mod moderation;
mod pins;
mod places;
mod playback_settings;
#[cfg(test)]
mod prepared_tests;
mod preview_settings;
pub(super) mod profile;
mod profile_parts;
mod provisioning;
mod reactions;
mod search;
mod server_photo;
mod server_theme;
mod settings;
mod storage;
mod uploads;
mod users;
mod video_limits;

use std::path::Path;

use rusqlite::Connection;
use rusqlite::config::DbConfig;

use super::StoreError;
use super::migrations::migrate;
pub(super) use chat::insert_spans;

/// Statements kept prepared: more than the code has, so that none pushes
/// another out.
const CACHED_STATEMENTS: usize = 128;

/// SQLite database opened and migrated. To be used only from the
/// database thread (see `Database`).
pub(crate) struct SqliteStore {
    connection: Connection,
}

impl SqliteStore {
    /// Opens the database file, creates it if needed and applies the migrations.
    pub(crate) fn open(path: &Path) -> Result<Self, StoreError> {
        Self::prepare(Connection::open(path)?)
    }

    /// In-memory database, for tests.
    #[cfg(test)]
    pub(crate) fn open_in_memory() -> Result<Self, StoreError> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut connection: Connection) -> Result<Self, StoreError> {
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        // Statement journals, savepoints and temporary tables stay in
        // memory: a server without a writable temporary folder (the Docker
        // image is built `FROM scratch`) would otherwise fail, with a disk
        // I/O error that ends the transaction, as soon as one of them
        // outgrows its in-memory buffer (B1 of 18/12/2026).
        connection.pragma_update(None, "temp_store", "MEMORY")?;
        // A plan never depends on the values given to its statement. Without
        // it, SQLite prepares again a cached statement at each use: rusqlite
        // clears its values, which counts as a change of what the plan was
        // chosen for.
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_QPSG, true)?;
        connection.set_prepared_statement_cache_capacity(CACHED_STATEMENTS);
        migrate(&mut connection)?;
        Ok(Self { connection })
    }
}

/// Converts a value read from the database to a validated type.
fn decode<T, E: std::fmt::Display>(result: Result<T, E>) -> Result<T, StoreError> {
    result.map_err(|error| StoreError::Corrupt(error.to_string()))
}

/// Role of a member whose key is listed in `admin_keys` (`admin`) or not.
fn role_from_sql(admin: bool) -> disvoice_protocol::Role {
    if admin {
        disvoice_protocol::Role::Admin
    } else {
        disvoice_protocol::Role::Member
    }
}

/// Converts a `COUNT(*)` read from SQLite.
fn size_from_sql(count: i64) -> Result<usize, StoreError> {
    decode(usize::try_from(count))
}

/// Converts an SQLite integer into a strictly positive `u64` identifier.
fn id_from_sql<M>(value: i64) -> Result<disvoice_protocol::Id<M>, StoreError> {
    let unsigned = decode(u64::try_from(value))?;
    decode(disvoice_protocol::Id::new(unsigned))
}

/// Converts an identifier into an SQLite integer.
fn id_to_sql<M>(id: disvoice_protocol::Id<M>) -> Result<i64, StoreError> {
    decode(i64::try_from(id.get()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Temporary tables and journals stay in memory (B1 of 18/12/2026):
    /// SQLite never needs a temporary folder.
    #[test]
    fn temporary_storage_stays_in_memory() {
        let store = SqliteStore::open_in_memory().unwrap();
        let mode: i64 = store
            .connection
            .query_row("PRAGMA temp_store", [], |row| row.get(0))
            .unwrap();
        // 2: MEMORY.
        assert_eq!(mode, 2);
    }
}
