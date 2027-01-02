//! What happens to an existing database before its migrations: one more recent
//! than this server is refused without being touched (F630), an older one is
//! copied first (F631, `copies`).

mod copies;
mod note;
#[cfg(test)]
mod tests;
mod version;

use std::path::{Path, PathBuf};

use disvoice_protocol::Timestamp;
use rusqlite::Connection;

use super::StoreError;
use super::migrations::{latest_version, migrate_noting};
use crate::provisioning::BACKUP_DIR;
pub(super) use copies::copy_into;
use copies::{Room, before_migration, latest_copy};
use note::State;
use version::version_on_disk;

/// Why an existing database was left as it is: the server does not start.
#[derive(Debug, thiserror::Error)]
pub enum UpgradeError {
    /// Written by a more recent server.
    #[error("{}", too_recent((database, folder), (*found, *known), copy.as_deref()))]
    TooRecent {
        /// Database file.
        database: PathBuf,
        /// Its version.
        found: i64,
        /// Most recent version that this server knows.
        known: i64,
        /// Folder of the copies.
        folder: PathBuf,
        /// Most recent copy that this server can open.
        copy: Option<PathBuf>,
    },
    /// Could not be copied before its migrations.
    #[error(
        "the database {} must be migrated from version {found} to version {known}, but it could \
         not be copied first into {}: {reason}. Nothing was migrated. The copy needs {room} in \
         this folder: make room there or check its permissions, then start the server again",
        database.display(), folder.display()
    )]
    NotCopied {
        /// Database file.
        database: PathBuf,
        /// Its version.
        found: i64,
        /// Version it must reach.
        known: i64,
        /// Folder of the copies.
        folder: PathBuf,
        /// What failed.
        reason: String,
        /// Space needed, and the one left.
        room: Room,
    },
    /// Its version could not be read.
    #[error("the database {} cannot be read: {source}", database.display())]
    Unreadable {
        /// Database file.
        database: PathBuf,
        /// Cause.
        source: std::io::Error,
    },
}

/// Text of [`UpgradeError::TooRecent`]: with Docker, which restarts the server
/// again and again, it is all that the admin sees.
fn too_recent(
    (database, folder): (&Path, &Path),
    (found, known): (i64, i64),
    copy: Option<&Path>,
) -> String {
    let (database, folder) = (database.display(), folder.display());
    let refusal = format!(
        "the database {database} is in version {found}, but this server only knows versions up \
         to {known}: a more recent server wrote it. Nothing was changed. Update the server"
    );
    match copy {
        Some(copy) => format!(
            "{refusal}. To stay on this version instead: stop the server, keep a copy of the \
             whole data folder, remove {database}, {database}-wal and {database}-shm, then copy \
             {} to {database}, with the same owner (cp -p), and \
             remove from the configuration file (disvoice.toml) the options that the more recent \
             server added: this one refuses those that it does not know, and names them. \
             Everything written since that copy is lost, messages and files included; its name \
             gives its date, in UTC",
            copy.display()
        ),
        None => format!(
            "{refusal}: {folder} holds no copy made before a migration that this server can open"
        ),
    }
}

/// Migrations that an existing database needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Upgrade {
    found: i64,
    known: i64,
}

/// What the database file needs before it is opened, `None` for a new or an
/// up-to-date one; a more recent one is refused. Writes nothing.
pub(super) fn check(database: &Path) -> Result<Option<Upgrade>, StoreError> {
    let known = latest_version();
    // Not a database, or not one yet: SQLite will tell.
    let found = version_on_disk(database)?.unwrap_or(0);
    if found > known {
        let folder = folder(database);
        let copy = latest_copy(&folder, known);
        return Err(UpgradeError::TooRecent {
            database: database.to_owned(),
            found,
            known,
            folder,
            copy,
        }
        .into());
    }
    Ok((found != 0 && found < known).then_some(Upgrade { found, known }))
}

impl Upgrade {
    /// Applies the migrations, once the database is copied as it was before
    /// the first of them. `connection` must be in WAL mode.
    pub(super) fn run(
        self,
        connection: &mut Connection,
        database: &Path,
        now: Timestamp,
    ) -> Result<(), StoreError> {
        let Self { found, known } = self;
        let folder = folder(database);
        let copy = before_migration((connection, database), &folder, found, now);
        let copy = copy.map_err(|failure| UpgradeError::NotCopied {
            database: database.to_owned(),
            found,
            known,
            folder: folder.clone(),
            reason: failure.reason,
            room: failure.room,
        })?;
        migrate_noting(connection, |connection| {
            let state = State::of(connection, database);
            if let Err(error) = note::note(&folder, &copy, state.as_ref()) {
                tracing::warn!("migration under way not noted: {error}");
            }
        })?;
        // Left there, it would not be trusted once the server has written.
        if let Err(error) = note::forget(&folder) {
            tracing::warn!("note of the migrations not deleted: {error}");
        }
        Ok(())
    }
}

/// Folder of the copies of this database.
fn folder(database: &Path) -> PathBuf {
    database.with_file_name(BACKUP_DIR)
}
