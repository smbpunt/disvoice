//! Implémentation SQLite des traits de stockage.

mod chat;
mod layout;
mod layout_edit;
mod moderation;
mod pins;
mod provisioning;
mod reactions;
mod search;
mod settings;
mod users;

use std::path::Path;

use rusqlite::Connection;

use super::StoreError;
use super::migrations::migrate;

/// Base SQLite ouverte et migrée. Ne s'utilise que depuis le thread de la
/// base (voir `Database`).
pub(crate) struct SqliteStore {
    connection: Connection,
}

impl SqliteStore {
    /// Ouvre le fichier de base, le crée au besoin et applique les migrations.
    pub(crate) fn open(path: &Path) -> Result<Self, StoreError> {
        Self::prepare(Connection::open(path)?)
    }

    /// Base en mémoire, pour les tests.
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

/// Convertit une valeur lue en base vers un type validé.
fn decode<T, E: std::fmt::Display>(result: Result<T, E>) -> Result<T, StoreError> {
    result.map_err(|error| StoreError::Corrupt(error.to_string()))
}

/// Convertit un entier SQLite en `u64` strictement positif d'identifiant.
fn id_from_sql<M>(value: i64) -> Result<disvoice_protocol::Id<M>, StoreError> {
    let unsigned = decode(u64::try_from(value))?;
    decode(disvoice_protocol::Id::new(unsigned))
}

/// Convertit un identifiant en entier SQLite.
fn id_to_sql<M>(id: disvoice_protocol::Id<M>) -> Result<i64, StoreError> {
    decode(i64::try_from(id.get()))
}
