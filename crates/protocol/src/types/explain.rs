//! « See as » (F610): what a role or a member may do in a channel, action by
//! action, and why. For the admins; the reason is the one the server decided
//! by.

use serde::{Deserialize, Serialize};

use crate::error::ValidationError;
use crate::known::Named;
use crate::types::ids::{RoleId, UserId};
use crate::types::lists::{BoundedList, ListRule, unique_by};
use crate::types::roles::RoleIds;
use crate::types::settings::{ChannelAction, SettingsScope};

/// Whose rights are explained. In JSON: `{"kind":"role","role_id":4}` or
/// `{"kind":"member","user_id":7}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccessSubject {
    /// Whoever has this role, and no other than it implies.
    Role {
        /// Role.
        role_id: RoleId,
    },
    /// A member, connected or not.
    Member {
        /// Member.
        user_id: UserId,
    },
}

/// Why an action is allowed. In JSON, tagged by `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccessGrant {
    /// An admin does everything, whatever the lists.
    Admin,
    /// Thanks to this role, the highest of theirs that the list names, by
    /// itself or through its parents.
    Role {
        /// Role.
        role_id: RoleId,
        /// Where the list is set.
        from: SettingsScope,
    },
    /// Moved into a voice channel that they do not see: they speak there for
    /// as long as they stay (F110).
    Moved,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// What is missing for an action. In JSON, tagged by `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccessLack {
    /// One of these roles, those of the list; an empty list: the admins alone.
    Roles {
        /// Roles of the list, from the highest.
        roles: RoleIds,
        /// Where the list is set.
        from: SettingsScope,
    },
    /// To see the channel, without which nothing is done there (F605): one of
    /// these roles; an empty list: the admins alone.
    Hidden {
        /// Roles of the list « See and join », from the highest.
        roles: RoleIds,
        /// Where that list is set.
        from: SettingsScope,
    },
    /// Music and videos are switched off for the whole server, admins included
    /// (F542).
    SwitchedOff,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

/// Yes or no, and why. In JSON: `{"answer":"yes","why":…}` or
/// `{"answer":"no","why":…}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", content = "why", rename_all = "snake_case")]
pub enum AccessAnswer {
    /// Allowed, for this reason.
    Yes(AccessGrant),
    /// Refused, for want of this.
    No(AccessLack),
}

/// Answer for an action. In JSON: `action`, then the fields of an
/// [`AccessAnswer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainedAction {
    /// Action.
    pub action: ChannelAction,
    /// Yes or no, and why.
    #[serde(flatten)]
    pub answer: AccessAnswer,
}

impl Named for ExplainedAction {
    type Word = ChannelAction;
    const AT: &'static str = "/action";
}

/// Rule for the explained actions: each once.
#[derive(Debug)]
pub enum ExplainedActionsRule {}
impl ListRule for ExplainedActionsRule {
    type Item = ExplainedAction;
    const FIELD: &'static str = "actions";
    const MIN: usize = 0;
    const MAX: usize = ChannelAction::ALL.len();
    fn check(items: &[ExplainedAction]) -> Result<(), ValidationError> {
        unique_by(items, |explained| explained.action, Self::FIELD)
    }
}

/// The actions that exist in a channel, in the order of the settings: ten, or
/// five for a text channel.
pub type ExplainedActions = BoundedList<ExplainedActionsRule>;
