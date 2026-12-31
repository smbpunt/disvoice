//! The rights as they are stored: those of one person, read by the job that
//! needs them, and those of everyone, published after each change.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, Role, UserId};
use rusqlite::OptionalExtension;

use super::{SqliteStore, decode, id_from_sql, id_to_sql, role_from_sql};
use crate::rights::{HistoryFloor, StoredRights, Viewer};
use crate::server_info::{LayoutStore, SettingsStore};
use crate::storage::StoreError;

/// Did something change the rights?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::storage) enum RightsTouch {
    /// Nothing did.
    #[default]
    Untouched,
    /// A role, a member, a channel or the switch of the playback did.
    Touched,
}

impl SqliteStore {
    /// Role of `user` at this very moment. An unknown identity is an error:
    /// whatever it asks for fails.
    pub(crate) fn role_now(&self, user: UserId) -> Result<Role, StoreError> {
        Ok(self.viewer_now(user, None)?.role)
    }

    /// What `user`, `guest` of a reserved voice channel or not (F110), may see
    /// at this very moment. To be read in the job that acts on it: read
    /// before, the right may be lost by then. An unknown identity is an error.
    pub(crate) fn viewer_now(
        &self,
        user: UserId,
        guest: Option<ChannelId>,
    ) -> Result<Viewer, StoreError> {
        let known: Option<(bool, i64)> = self
            .connection
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM admin_keys a WHERE a.public_key = u.public_key),
                        u.history_floor
                 FROM users u WHERE u.id = ?1",
            )?
            .query_row([id_to_sql(user)?], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        let (admin, floor) =
            known.ok_or_else(|| StoreError::Corrupt(format!("user {user} unknown")))?;
        let floor = HistoryFloor::new(decode(u64::try_from(floor))?);
        Ok(Viewer {
            guest,
            ..Viewer::new(role_from_sql(admin), floor)
        })
    }

    /// The rights of everyone.
    pub(in crate::storage) fn stored_rights(&self) -> Result<StoredRights, StoreError> {
        Ok(StoredRights {
            roles: self.roles()?,
            layout: self.layout()?,
            playback: self.server_settings()?.playback.state,
        })
    }

    fn roles(&self) -> Result<HashMap<UserId, Role>, StoreError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT u.id, EXISTS (SELECT 1 FROM admin_keys a WHERE a.public_key = u.public_key)
             FROM users u",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.map(|row| {
            let (id, admin) = row?;
            Ok((id_from_sql(id)?, role_from_sql(admin)))
        })
        .collect()
    }

    /// Did a committed write touch the rights since the last call?
    pub(in crate::storage) fn take_rights_touch(&mut self) -> RightsTouch {
        std::mem::take(&mut self.rights)
    }
}

#[cfg(test)]
mod tests;
