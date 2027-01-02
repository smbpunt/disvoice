//! What a change would do that one agrees to first (F596, F609, F614): the
//! channels it opens, those it keeps for less time, those that a deleted role
//! closes. The server refuses the change and says so
//! (`confirmation_required`); the same request, sent again with the identifier
//! of what was shown, goes through as long as it would still do exactly that.

use serde::{Deserialize, Serialize};

use crate::constants::MAX_IMPACT_CHANNELS;
use crate::error::ValidationError;
use crate::types::binary::ImpactId;
use crate::types::ids::{ChannelId, RoleId};
use crate::types::lists::{BoundedList, ListRule, unique_by};
use crate::types::profile::MemberCount;
use crate::types::roles::RoleIds;
use crate::types::storage::{CleanupCount, Retention};

/// A change that waits for an agreement. In JSON: `id`, then the fields of its
/// [`ImpactKind`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Impact {
    /// What to send back as `confirmed` to agree to it.
    pub id: ImpactId,
    /// What it would do.
    #[serde(flatten)]
    pub kind: ImpactKind,
}

/// What a change would do. In JSON, tagged by `kind`: `"channels"` or
/// `"role_deleted"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImpactKind {
    /// Channels shown to more roles, or kept for less time; not both empty.
    Channels {
        /// Channels that more roles would see (F609). Always empty for whoever
        /// is not an admin, to whom such a change is refused (F599).
        opened: ViewChanges,
        /// Channels whose files or messages would be kept for less time (F614).
        shortened: KeepChanges,
        /// What would leave them at once, all together: an estimate, which
        /// `id` does not cover.
        leaving: CleanupCount,
    },
    /// A deleted role (F596).
    RoleDeleted {
        /// Role.
        role_id: RoleId,
        /// How many members lose it.
        holders: MemberCount,
        /// Channels that some member would see no more; never empty.
        closed: ViewChanges,
    },
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Who sees a channel, before and after: roles, those that have the rights of
/// another one included, from the highest. The admins always see it and are
/// left out: an empty list is « admins alone ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewChange {
    /// Channel.
    pub channel_id: ChannelId,
    /// « Today ».
    pub before: RoleIds,
    /// « Then ».
    pub after: RoleIds,
}

/// How long a channel keeps its files and its messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// Files.
    pub keep_files: Retention,
    /// Messages.
    pub keep_messages: Retention,
}

/// How long a channel is kept, before and after.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepChange {
    /// Channel.
    pub channel_id: ChannelId,
    /// « Today ».
    pub before: Kept,
    /// « Then ».
    pub after: Kept,
}

/// Rule for the channels of an impact: each once.
#[derive(Debug)]
pub enum ViewChangesRule {}
impl ListRule for ViewChangesRule {
    type Item = ViewChange;
    const FIELD: &'static str = "channels";
    const MIN: usize = 0;
    const MAX: usize = MAX_IMPACT_CHANNELS;
    fn check(items: &[ViewChange]) -> Result<(), ValidationError> {
        unique_by(items, |change| change.channel_id, Self::FIELD)
    }
}

/// Channels seen by other roles, the first ones listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewChanges {
    /// At most 50, in the order of the server.
    pub channels: BoundedList<ViewChangesRule>,
    /// How many there are, listed or not.
    pub total: u32,
}

/// Rule for the channels of an impact: each once.
#[derive(Debug)]
pub enum KeepChangesRule {}
impl ListRule for KeepChangesRule {
    type Item = KeepChange;
    const FIELD: &'static str = "channels";
    const MIN: usize = 0;
    const MAX: usize = MAX_IMPACT_CHANNELS;
    fn check(items: &[KeepChange]) -> Result<(), ValidationError> {
        unique_by(items, |change| change.channel_id, Self::FIELD)
    }
}

/// Channels kept for less time, the first ones listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepChanges {
    /// At most 50, in the order of the server.
    pub channels: BoundedList<KeepChangesRule>,
    /// How many there are, listed or not.
    pub total: u32,
}
