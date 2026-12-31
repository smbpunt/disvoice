//! The rights of everyone at one instant: who has which role, and the
//! channels as they are set. Built on the database thread after each
//! committed change and handed whole to the registry, to the voice and to the
//! playback (`storage::RightsFollower`): none of them ever holds the role of
//! one instant with the channels of another.
//!
//! It never changes: a newer one replaces it. What a person may do in the
//! voice and in the playback is asked to it, in `voice`, `video` and
//! `playback`; an identity or a channel it does not know has no right.

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, ChannelInfo, FeatureState, Role, UserId};

use super::{Action, Denied, authorize};
use crate::server_info::Layout;

/// Number of a table, increasing in the order of the writes in the database;
/// 0 is the empty table that everyone starts with.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RightsRevision(u64);

impl RightsRevision {
    /// The number after this one.
    pub(crate) fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

/// What the database holds of the rights at one instant.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct StoredRights {
    /// Role of every known identity, connected or not.
    pub(crate) roles: HashMap<UserId, Role>,
    /// Categories and channels, with their settings.
    pub(crate) layout: Layout,
    /// Music and videos, switched on or off for the server (F542).
    pub(crate) playback: FeatureState,
}

/// The rights of everyone, as of its revision.
#[derive(Debug, Default)]
pub(crate) struct RightsTable {
    revision: RightsRevision,
    stored: StoredRights,
}

impl RightsTable {
    /// Table of this number.
    pub(crate) fn new(revision: RightsRevision, stored: StoredRights) -> Self {
        Self { revision, stored }
    }

    /// Its number.
    pub(crate) fn revision(&self) -> RightsRevision {
        self.revision
    }

    /// Categories and channels, before filtering what each person sees.
    pub(crate) fn layout(&self) -> &Layout {
        &self.stored.layout
    }

    /// Role of this identity; `None` if it is unknown.
    pub(crate) fn role_of(&self, user: UserId) -> Option<Role> {
        self.stored.roles.get(&user).copied()
    }

    /// Authorizes `user` to do `action`; an unknown identity may do nothing.
    pub(crate) fn authorize(&self, user: UserId, action: Action) -> Result<(), Denied> {
        match self.role_of(user) {
            Some(role) => authorize(role, action),
            None => Err(Denied { role: None, action }),
        }
    }

    pub(super) fn channel(&self, id: ChannelId) -> Option<&ChannelInfo> {
        self.stored.layout.channels.iter().find(|c| c.id == id)
    }

    pub(super) fn playback(&self) -> FeatureState {
        self.stored.playback
    }
}

#[cfg(test)]
pub(crate) mod tests;
