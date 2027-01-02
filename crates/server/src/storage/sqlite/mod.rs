//! SQLite implementation of the storage traits.

mod access;
mod avatars;
mod channel_settings;
mod chat;
mod conversations;
mod files;
mod gifs;
mod layout;
mod layout_edit;
mod link_previews;
mod members;
mod moderation;
mod pins;
mod places;
mod playback_settings;
mod preview_settings;
pub(super) mod profile;
mod profile_parts;
mod provisioning;
mod reactions;
mod rights;
mod roles;
mod search;
mod server_photo;
mod server_theme;
mod settings;
mod storage;
mod traces;
mod uploads;
mod users;
mod video_limits;

use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;

use disvoice_protocol::Timestamp;
use rusqlite::Connection;

use super::StoreError;
use super::migrations::migrate;
use super::upgrade;
use crate::rights::{Accesses, Channels, Roles};
use access::Reconciliation;
pub(super) use chat::insert_spans;
pub(super) use rights::RightsTouch;

/// SQLite database opened and migrated. To be used only from the
/// database thread (see `Database`).
pub(crate) struct SqliteStore {
    connection: Connection,
    /// Did a write touch the rights since they were last published? Every
    /// writer of a role, of a member or of a channel says so.
    rights: RightsTouch,
    /// The roles, as last read from the database; `None` once a write touched
    /// them. Every job needs them, and nobody else writes in this database.
    roles: RefCell<Option<Arc<Roles>>>,
    /// The channels and what applies to them, in the same way.
    channels: RefCell<Option<Arc<Channels>>>,
    /// Since when everyone reads each channel: what the database holds.
    access: Arc<Accesses>,
    /// Was it compared with the rights since these were last touched?
    reconciliation: Reconciliation,
}

impl SqliteStore {
    /// Opens the database file, creates it if needed and applies the
    /// migrations, once the database is copied beside it, in a copy dated
    /// `now`. A database more recent than the server is refused untouched.
    pub(crate) fn open(path: &Path, now: Timestamp) -> Result<Self, StoreError> {
        let upgrade = upgrade::check(path)?;
        let mut connection = Connection::open(path)?;
        configure(&connection)?;
        if let Some(upgrade) = upgrade {
            upgrade.run(&mut connection, path, now)?;
        }
        Self::prepare(connection)
    }

    /// In-memory database, for tests.
    #[cfg(test)]
    pub(crate) fn open_in_memory() -> Result<Self, StoreError> {
        let connection = Connection::open_in_memory()?;
        configure(&connection)?;
        Self::prepare(connection)
    }

    fn prepare(mut connection: Connection) -> Result<Self, StoreError> {
        migrate(&mut connection)?;
        let access = Arc::new(access::load(&connection)?);
        let mut store = Self {
            connection,
            rights: RightsTouch::default(),
            roles: RefCell::default(),
            channels: RefCell::default(),
            access,
            // A migration leaves rows to those who see nothing.
            reconciliation: Reconciliation::Due,
        };
        store.settle_access()?;
        Ok(store)
    }
}

/// Settings of the connection, which SQLite does not all keep in the file.
fn configure(connection: &Connection) -> rusqlite::Result<()> {
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "journal_mode", "WAL")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    // Statement journals, savepoints and temporary tables stay in
    // memory: a server without a writable temporary folder (the Docker
    // image is built `FROM scratch`) would otherwise fail, with a disk
    // I/O error that ends the transaction, as soon as one of them
    // outgrows its in-memory buffer (B1 of 18/12/2026).
    connection.pragma_update(None, "temp_store", "MEMORY")
}

/// Converts a value read from the database to a validated type.
fn decode<T, E: std::fmt::Display>(result: Result<T, E>) -> Result<T, StoreError> {
    result.map_err(|error| StoreError::Corrupt(error.to_string()))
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
