//! Application of a configuration in SQLite: message counts,
//! enclosing transaction and backup through `VACUUM INTO` (F84).

use std::path::Path;

use disvoice_protocol::ChannelId;

use super::{SqliteStore, decode, id_from_sql};
use crate::provisioning::{Atomic, ConfigStateStore, Snapshot};
use crate::storage::StoreError;

impl ConfigStateStore for SqliteStore {
    fn message_counts(&self) -> Result<Vec<(ChannelId, u64)>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT channel_id, COUNT(*) FROM messages GROUP BY channel_id ORDER BY channel_id",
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
    /// nests in this one.
    fn atomically<R, E: From<StoreError>>(
        &mut self,
        job: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<R, E> {
        self.connection
            .execute_batch("BEGIN IMMEDIATE")
            .map_err(StoreError::from)?;
        let result = job(self);
        let ending = match result {
            Ok(_) => self.connection.execute_batch("COMMIT"),
            Err(_) => self.connection.execute_batch("ROLLBACK"),
        };
        if let Err(error) = ending {
            self.roll_back_if_open();
            return Err(StoreError::from(error).into());
        }
        result
    }
}

impl SqliteStore {
    /// Cancels a transaction left open after a refused `COMMIT`.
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
