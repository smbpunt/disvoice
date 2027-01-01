//! Since when everyone reads each channel, in memory (F608).

use super::MemoryStore;
use crate::rights::{HistoryFloor, Sight};
use crate::roles::RolesReader;
use crate::server_info::LayoutStore;
use crate::storage::StoreError;

/// When the floors follow the rights.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Pace {
    /// After each write.
    #[default]
    EachWrite,
    /// At the end of the transaction in progress.
    AtTheEnd,
}

impl MemoryStore {
    /// The rights changed: so do the floors, unless a transaction does it at its
    /// end.
    pub(super) fn follow_rights(&mut self) -> Result<(), StoreError> {
        match self.pace {
            Pace::EachWrite => self.reconcile_access(),
            Pace::AtTheEnd => Ok(()),
        }
    }

    /// Whoever gained a channel reads it from the last message that exists,
    /// whoever lost it has no floor left.
    pub(super) fn reconcile_access(&mut self) -> Result<(), StoreError> {
        let (roles, channels) = (self.roles_now()?, self.channels_now()?);
        let sight = Sight {
            roles: &roles,
            channels: &channels,
        };
        let banned = self.bans.iter().map(|(key, _)| key);
        let banned: Vec<_> = banned.filter(|key| !self.returned.contains(*key)).collect();
        let banned = self
            .users
            .iter()
            .filter(|user| banned.contains(&&user.public_key));
        let banned = banned.map(|user| user.id).collect();
        let change = self.access.change_to(sight, &banned);
        let last = HistoryFloor::new(self.last_message_id());
        self.access = self.access.after(&change, last);
        Ok(())
    }
}
