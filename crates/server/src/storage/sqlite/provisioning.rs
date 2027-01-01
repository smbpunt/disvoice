//! Application of a configuration in SQLite: message counts,
//! enclosing transaction and backup through `VACUUM INTO` (F84).

use std::path::Path;
use std::sync::Arc;

use disvoice_protocol::ChannelId;

use super::{SqliteStore, decode, id_from_sql};
use crate::provisioning::{Atomic, ConfigStateStore, Snapshot};
use crate::storage::StoreError;

impl ConfigStateStore for SqliteStore {
    fn message_counts(&self) -> Result<Vec<(ChannelId, u64)>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT m.channel_id, COUNT(*) FROM messages m
             JOIN channels c ON c.id = m.channel_id AND c.place = 'layout'
             GROUP BY m.channel_id ORDER BY m.channel_id",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get(1)?)))?;
        rows.map(|row| {
            let (channel, count): (i64, i64) = row?;
            Ok((id_from_sql(channel)?, decode(u64::try_from(count))?))
        })
        .collect()
    }
}

impl Atomic for SqliteStore {
    /// `BEGIN IMMEDIATE` takes the write lock right away; writers
    /// that open their own transaction use a savepoint, which
    /// nests in this one. A failed job returns its own error: SQLite may
    /// already have ended the transaction itself (disk I/O error, disk
    /// full), and the rollback then has nothing left to cancel.
    fn atomically<R, E: From<StoreError>>(
        &mut self,
        job: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<R, E> {
        self.connection
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(StoreError::from)?;
        let touched = self.rights;
        let (access, reconciliation) = (Arc::clone(&self.access), self.reconciliation);
        // Who reads what since when changes with the rights, or not at all.
        let result = job(self).and_then(|done| {
            self.reconcile_access()?;
            Ok(done)
        });
        let ending = if result.is_ok() {
            self.connection.execute_batch("COMMIT")
        } else {
            Ok(())
        };
        self.roll_back_if_open();
        let result = match ending {
            Ok(()) => result,
            Err(error) => Err(StoreError::from(error).into()),
        };
        if result.is_err() {
            // What was written is cancelled: it touched nothing.
            self.rights = touched;
            (self.access, self.reconciliation) = (access, reconciliation);
            // Nor are the roles and the channels those read meanwhile.
            self.forget_roles();
            self.forget_channels();
        }
        result
    }
}

impl SqliteStore {
    /// Cancels the transaction still open after a failed job or a refused
    /// `COMMIT`; nothing if SQLite already ended it.
    fn roll_back_if_open(&self) {
        if !self.connection.is_autocommit()
            && let Err(error) = self.connection.execute_batch("ROLLBACK")
        {
            tracing::error!("transaction rollback impossible: {error}");
        }
    }
}

impl Snapshot for SqliteStore {
    /// Consistent copy even in WAL mode, in one statement.
    fn snapshot_into(&self, path: &Path) -> Result<(), StoreError> {
        let target = path
            .to_str()
            .ok_or_else(|| StoreError::Corrupt(format!("non-UTF-8 path: {}", path.display())))?;
        self.connection.execute("VACUUM INTO ?1", [target])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> SqliteStore {
        SqliteStore::open_in_memory().unwrap()
    }

    fn failed() -> Result<(), StoreError> {
        Err(StoreError::Corrupt("job failed".into()))
    }

    /// B1 of 18/12/2026: the transaction ended inside the job (as SQLite
    /// does on a disk I/O error); the job's own error comes back, not the
    /// one of a rollback with nothing to cancel.
    #[test]
    fn a_job_whose_transaction_ended_keeps_its_own_error() {
        let mut store = store();
        let result = store.atomically(|store| {
            store.connection.execute_batch("ROLLBACK")?;
            failed()
        });
        assert!(
            matches!(&result, Err(StoreError::Corrupt(why)) if why == "job failed"),
            "{result:?}"
        );
        assert!(store.connection.is_autocommit());
        assert!(store.atomically(|_| Ok::<_, StoreError>(())).is_ok());
    }

    /// A failed job keeps its error and leaves nothing written, nor a
    /// transaction open.
    #[test]
    fn a_failed_job_is_rolled_back_with_its_error() {
        let mut store = store();
        let result = store.atomically(|store| {
            store
                .connection
                .execute("CREATE TABLE written (id INTEGER)", [])?;
            failed()
        });
        assert!(matches!(result, Err(StoreError::Corrupt(_))), "{result:?}");
        assert!(store.connection.is_autocommit());
        let tables: i64 = store
            .connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'written'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 0);
    }
}
