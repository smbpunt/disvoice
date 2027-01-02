//! SQLite storage. The storage traits are defined by their
//! consumers (`auth`, `bootstrap`, `server_info`); this module provides
//! the SQLite implementation and the dedicated thread that runs it.

mod database;
#[cfg(test)]
pub(crate) mod memory;
mod migrations;
mod publication;
mod sqlite;
mod upgrade;

pub(crate) use database::Database;
pub(crate) use publication::RightsFollower;
pub(crate) use sqlite::SqliteStore;

/// Storage error.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// SQLite error.
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Database left as it is at startup: more recent than the server, or
    /// not copied before its migrations (F630, F631).
    #[error(transparent)]
    Upgrade(#[from] upgrade::UpgradeError),
    /// Invalid data read from the database.
    #[error("invalid data in the database: {0}")]
    Corrupt(String),
    /// The database has not been initialized yet.
    #[error("database not initialized")]
    NotInitialized,
    /// The database thread stopped.
    #[error("database unavailable")]
    Unavailable,
}
