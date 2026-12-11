//! SQLite implementation of the storage traits.

mod chat;
mod files;
mod gifs;
mod layout;
mod layout_edit;
mod moderation;
mod pins;
mod provisioning;
mod reactions;
mod search;
mod settings;
mod storage;
mod users;

use std::path::Path;

use rusqlite::Connection;

use super::StoreError;
use super::migrations::migrate;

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
        migrate(&mut connection)?;
        Ok(Self { connection })
    }
}

/// Converts a value read from the database to a validated type.
fn decode<T, E: std::fmt::Display>(result: Result<T, E>) -> Result<T, StoreError> {
    result.map_err(|error| StoreError::Corrupt(error.to_string()))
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
