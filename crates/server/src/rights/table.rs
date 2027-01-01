//! The rights of everyone at one instant: the roles, who has which, and the
//! channels as they are set. Built on the database thread after each
//! committed change and handed whole to the registry, to the voice and to the
//! playback (`storage::RightsFollower`): none of them ever holds the roles of
//! one instant with the channels of another.
//!
//! It never changes: a newer one replaces it. What a person may do in the
//! voice and in the playback is asked to it, in `voice`, `video` and
//! `playback`; an identity or a channel it does not know has no right.

use std::collections::HashMap;
use std::sync::Arc;

use disvoice_protocol::{ChannelId, ErrorCode, FeatureState, UserId};

use super::{
    Accesses, Action, ChannelRules, Channels, Denied, Powers, Roles, Traces, WhyNot, authorize,
};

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
    /// Roles, and those of every known identity, connected or not.
    pub(crate) roles: Arc<Roles>,
    /// Categories and channels, with what applies to each.
    pub(crate) channels: Arc<Channels>,
    /// Since when everyone reads each channel that they see (F608).
    pub(crate) access: Arc<Accesses>,
    /// Music and videos, switched on or off for the server (F542).
    pub(crate) playback: FeatureState,
}

/// The rights of everyone, as of its revision.
#[derive(Debug, Default)]
pub(crate) struct RightsTable {
    revision: RightsRevision,
    stored: StoredRights,
    /// Where those whose roles changed since the table before can be read
    /// (F602).
    traces: HashMap<UserId, Traces>,
}

impl RightsTable {
    /// Table of this number.
    pub(crate) fn new(revision: RightsRevision, stored: StoredRights) -> Self {
        Self {
            revision,
            stored,
            traces: HashMap::new(),
        }
    }

    /// The same, with where each member moved since the table before
    /// ([`Roles::moved_since`]) can be read.
    pub(crate) fn with_traces(self, traces: HashMap<UserId, Traces>) -> Self {
        Self { traces, ..self }
    }

    /// Where this member can be read, if their roles just changed.
    pub(crate) fn traces_of(&self, user: UserId) -> Option<&Traces> {
        self.traces.get(&user)
    }

    /// Its number.
    pub(crate) fn revision(&self) -> RightsRevision {
        self.revision
    }

    /// Categories and channels, before filtering what each person sees.
    pub(crate) fn channels(&self) -> &Channels {
        &self.stored.channels
    }

    /// The roles, and who has them.
    pub(crate) fn roles(&self) -> &Roles {
        &self.stored.roles
    }

    /// The same, to be kept.
    pub(crate) fn shared_roles(&self) -> Arc<Roles> {
        Arc::clone(&self.stored.roles)
    }

    /// Since when everyone reads each channel.
    pub(crate) fn access(&self) -> &Arc<Accesses> {
        &self.stored.access
    }

    /// What this identity may do; `None` if it is unknown.
    pub(crate) fn powers_of(&self, user: UserId) -> Option<Powers> {
        self.roles().powers_of(user)
    }

    /// Authorizes `user` to do `action`; an unknown identity may do nothing.
    pub(crate) fn authorize(&self, user: UserId, action: Action) -> Result<(), Denied> {
        match self.powers_of(user) {
            Some(powers) => authorize(powers, action),
            None => Err(Denied::action(action, WhyNot::UnknownIdentity)),
        }
    }

    pub(super) fn channel(&self, id: ChannelId) -> Option<&ChannelRules> {
        self.channels().rules(id)
    }

    /// Voice channel of the layout: `not_found` if it does not exist,
    /// `invalid_state` if it is text.
    pub(crate) fn voice_channel(&self, id: ChannelId) -> Result<&ChannelRules, ErrorCode> {
        self.channels().voice_channel(id)
    }

    pub(super) fn playback(&self) -> FeatureState {
        self.stored.playback
    }
}

#[cfg(test)]
pub(crate) mod tests;
