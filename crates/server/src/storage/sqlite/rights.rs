//! The rights as they are stored: those of one person, read by the job that
//! needs them, and those of everyone, published after each change.

use std::sync::Arc;

use disvoice_protocol::{ChannelId, UserId};

use super::SqliteStore;
use crate::rights::{Powers, StoredRights, Viewer};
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
        Ok(Viewer {
            guest,
            ..Viewer::new(self.powers_now(user)?)
        })
    }

    /// The rights of everyone, and since when they read each channel: both of
    /// the same instant.
    pub(crate) fn stored_rights(&self) -> Result<StoredRights, StoreError> {
        Ok(StoredRights {
            roles: self.roles_now()?,
            channels: self.channels_now()?,
            access: Arc::clone(&self.access),
            playback: self.server_settings()?.playback.state,
        })
    }

    /// Did a committed write touch the rights since the last call?
    pub(in crate::storage) fn take_rights_touch(&mut self) -> RightsTouch {
        std::mem::take(&mut self.rights)
    }

    /// The floors follow the rights, if a failure left them behind: to be done
    /// before the rights are published.
    pub(in crate::storage) fn catch_up_access(&mut self) -> Result<(), StoreError> {
        self.settle_access()
    }

    /// Something changed the rights, but neither the roles nor who has them.
    /// Once it is written.
    pub(super) fn touch_rights(&mut self) -> Result<(), StoreError> {
        self.rights = RightsTouch::Touched;
        self.forget_channels();
        self.touch_access()
    }

    /// A role, who has it, or a member changed.
    pub(super) fn touch_roles(&mut self) -> Result<(), StoreError> {
        self.forget_roles();
        self.touch_rights()
    }

    /// A ban began or ended: who reads what changed, and nothing else.
    pub(super) fn touch_bans(&mut self) -> Result<(), StoreError> {
        self.rights = RightsTouch::Touched;
        self.touch_access()
    }
}

#[cfg(test)]
mod tests;
