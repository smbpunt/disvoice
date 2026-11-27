//! Stockage SQLite. Les traits de stockage sont définis par leurs
//! consommateurs (`auth`, `bootstrap`, `server_info`) ; ce module fournit
//! l'implémentation SQLite et le thread dédié qui l'exécute.

mod database;
#[cfg(test)]
pub(crate) mod memory;
mod migrations;
mod sqlite;

pub(crate) use database::Database;
pub(crate) use sqlite::SqliteStore;

/// Erreur de stockage.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// Erreur SQLite.
    #[error("erreur SQLite : {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Donnée lue en base invalide.
    #[error("donnée invalide en base : {0}")]
    Corrupt(String),
    /// La base n'a pas encore été initialisée.
    #[error("base non initialisée")]
    NotInitialized,
    /// Le thread de la base s'est arrêté.
    #[error("base de données indisponible")]
    Unavailable,
}
