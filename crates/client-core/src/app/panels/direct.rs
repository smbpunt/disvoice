//! The direct messages part of the "Profile" tab (F335, F339): the list
//! of my blocked members, as the server gives it, and how my refusal of
//! direct messages is being saved. Pure state: the model sends.

use disvoice_protocol::BlockedUser;

use super::profile::PartState;
use crate::i18n::Translated;

/// What the tab holds of my direct messages on the chosen server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DirectPart {
    /// Ticket of the last `fetch_blocked`: an older answer is ignored.
    pub(crate) ticket: u64,
    /// My blocked members, as last read.
    pub(crate) blocked: BlockedReading,
    /// Saving of « Refuser les messages privés ».
    pub(crate) policy: PartState,
}

/// My blocked members, read with `fetch_blocked`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum BlockedReading {
    /// Being read.
    #[default]
    Pending,
    /// The reading failed, and why.
    Failed(Translated),
    /// Read: by nickname, as the server gives them.
    Read(Vec<BlockedUser>),
}
