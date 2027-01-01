//! Since when everyone reads each channel (`channel_access`, F608). Written by
//! [`SqliteStore::reconcile_access`] alone, in the transaction of each change
//! of the rights, and kept in memory: nobody else writes in this database.

use std::collections::HashSet;

use disvoice_protocol::{ChannelId, UserId};
use rusqlite::{Connection, params};

use super::{SqliteStore, decode, id_from_sql, id_to_sql};
use crate::provisioning::Atomic;
use crate::rights::{Accesses, HistoryFloor, Sight};
use crate::roles::RolesReader;
use crate::server_info::LayoutStore;
use crate::storage::StoreError;

/// Do the floors follow who sees what?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reconciliation {
    /// They do.
    Done,
    /// The rights were touched since.
    Due,
}

/// Every floor of the database.
pub(super) fn load(connection: &Connection) -> Result<Accesses, StoreError> {
    let mut statement =
        connection.prepare("SELECT channel_id, user_id, floor_message_id FROM channel_access")?;
    let rows = statement.query_map([], |row| {
        let row: (i64, i64, i64) = (row.get(0)?, row.get(1)?, row.get(2)?);
        Ok(row)
    })?;
    let floors = rows.map(|row| {
        let (channel, user, floor) = row?;
        let floor = HistoryFloor::new(decode(u64::try_from(floor))?);
        Ok(((id_from_sql(channel)?, id_from_sql(user)?), floor))
    });
    Ok(Accesses::of(
        floors.collect::<Result<Vec<_>, StoreError>>()?,
    ))
}

impl SqliteStore {
    /// Floor of `user` in this channel; `None` if they do not see it.
    pub(super) fn access(&self, channel: ChannelId, user: UserId) -> Option<HistoryFloor> {
        self.access.since(channel, user)
    }

    /// The rights were touched: the floors follow before the transaction in
    /// progress ends, or at once without any.
    pub(super) fn touch_access(&mut self) -> Result<(), StoreError> {
        self.reconciliation = Reconciliation::Due;
        if self.connection.is_autocommit() {
            self.settle_access()
        } else {
            Ok(())
        }
    }

    /// Makes the floors follow, if they do not, in a transaction of its own.
    pub(super) fn settle_access(&mut self) -> Result<(), StoreError> {
        match self.reconciliation {
            Reconciliation::Done => Ok(()),
            Reconciliation::Due => self.atomically(|_| Ok(())),
        }
    }

    /// Compares who sees what with the floors: whoever gained a channel reads it
    /// from the last message that exists, whoever lost it has no floor left. To
    /// be run last in a transaction that touched the rights: what was lost and
    /// found again in between did not change.
    pub(super) fn reconcile_access(&mut self) -> Result<(), StoreError> {
        if self.reconciliation == Reconciliation::Done {
            return Ok(());
        }
        let (roles, channels) = (self.roles_now()?, self.channels_now()?);
        let sight = Sight {
            roles: &roles,
            channels: &channels,
        };
        let change = self.access.change_to(sight, &self.banned_users()?);
        if !change.is_empty() {
            let last = self.newest_message()?;
            self.write_lost(&change.lost)?;
            self.write_gained(&change.gained, last)?;
            self.access = self.access.after(&change, HistoryFloor::new(last)).into();
        }
        self.reconciliation = Reconciliation::Done;
        Ok(())
    }

    /// Known members whose ban is not over, or who did not come back since.
    fn banned_users(&self) -> Result<HashSet<UserId>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT u.id FROM bans b JOIN users u ON u.public_key = b.public_key
             WHERE b.ended = 0",
        )?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.map(|id| id_from_sql(id?)).collect()
    }

    /// The last message that exists; an identifier is never given again.
    fn newest_message(&self) -> Result<u64, StoreError> {
        let last: i64 =
            self.connection
                .query_row("SELECT COALESCE(MAX(id), 0) FROM messages", [], |row| {
                    row.get(0)
                })?;
        decode(u64::try_from(last))
    }

    fn write_lost(&self, lost: &[(ChannelId, UserId)]) -> Result<(), StoreError> {
        let mut statement = self
            .connection
            .prepare_cached("DELETE FROM channel_access WHERE channel_id = ?1 AND user_id = ?2")?;
        for (channel, user) in lost {
            statement.execute(params![id_to_sql(*channel)?, id_to_sql(*user)?])?;
        }
        Ok(())
    }

    fn write_gained(&self, gained: &[(ChannelId, UserId)], last: u64) -> Result<(), StoreError> {
        let last = decode(i64::try_from(last))?;
        let mut statement = self.connection.prepare_cached(
            "INSERT INTO channel_access (channel_id, user_id, floor_message_id)
             VALUES (?1, ?2, ?3)",
        )?;
        for (channel, user) in gained {
            statement.execute(params![id_to_sql(*channel)?, id_to_sql(*user)?, last])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
