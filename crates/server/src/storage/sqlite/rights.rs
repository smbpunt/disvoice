//! The rights as they are stored: those of one person, read by the job that
//! needs them, and those of everyone, published after each change.

use disvoice_protocol::{ChannelId, UserId};
use rusqlite::OptionalExtension;

use super::{SqliteStore, decode, id_to_sql};
use crate::rights::{HistoryFloor, Powers, StoredRights, Viewer};
use crate::roles::{RolesReader, powers_in};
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
    /// What `user` may do at this very moment. An unknown identity is an error:
    /// whatever it asks for fails.
    pub(crate) fn powers_now(&self, user: UserId) -> Result<Powers, StoreError> {
        powers_in(self, user)
    }

    /// What `user`, `guest` of a reserved voice channel or not (F110), may see
    /// at this very moment. To be read in the job that acts on it: read
    /// before, the right may be lost by then. An unknown identity is an error.
    pub(crate) fn viewer_now(
        &self,
        user: UserId,
        guest: Option<ChannelId>,
    ) -> Result<Viewer, StoreError> {
        let powers = self.powers_now(user)?;
        let floor: Option<i64> = self
            .connection
            .prepare_cached("SELECT history_floor FROM users WHERE id = ?1")?
            .query_row([id_to_sql(user)?], |row| row.get(0))
            .optional()?;
        let floor = floor.ok_or_else(|| StoreError::Corrupt(format!("user {user} unknown")))?;
        let floor = HistoryFloor::new(decode(u64::try_from(floor))?);
        Ok(Viewer {
            guest,
            ..Viewer::new(powers, floor)
        })
    }

    /// The rights of everyone.
    pub(in crate::storage) fn stored_rights(&self) -> Result<StoredRights, StoreError> {
        Ok(StoredRights {
            roles: self.roles_now()?,
            channels: self.channels_now()?,
            playback: self.server_settings()?.playback.state,
        })
    }

    /// Did a committed write touch the rights since the last call?
    pub(in crate::storage) fn take_rights_touch(&mut self) -> RightsTouch {
        std::mem::take(&mut self.rights)
    }

    /// Something changed the rights, but neither the roles nor who has them.
    pub(super) fn touch_rights(&mut self) {
        self.rights = RightsTouch::Touched;
        self.forget_channels();
    }

    /// A role, who has it, or a member changed.
    pub(super) fn touch_roles(&mut self) {
        self.touch_rights();
        self.forget_roles();
    }
}

#[cfg(test)]
mod tests;
