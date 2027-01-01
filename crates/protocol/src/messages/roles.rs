//! Messages added by protocol 17: the roles of the server and who has them
//! (F592 to F596, F598).

use serde::{Deserialize, Serialize};

use crate::types::binary::ImpactId;
use crate::types::ids::{RoleId, UserId};
use crate::types::roles::{
    ChangedMembers, RightState, RoleColor, RoleName, RolesView, ServerRight,
};
use crate::types::values::Position;

/// Request of protocol 17, tagged by the `type` field; carried by
/// `ClientMessage::Roles`. Only `grant_role` and `revoke_role` are open to
/// whoever gives roles; the others are for the admins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RoleRequest {
    /// Creates a role, just above its parent, or above the visitors when its
    /// parent is everybody (F595).
    CreateRole {
        /// Name.
        name: RoleName,
        /// Color.
        color: RoleColor,
        /// Role whose rights it has too.
        parent_id: RoleId,
    },
    /// Renames a role, built-in ones included.
    RenameRole {
        /// Role.
        role_id: RoleId,
        /// New name.
        name: RoleName,
    },
    /// Changes the color of a role, built-in ones included.
    SetRoleColor {
        /// Role.
        role_id: RoleId,
        /// New color.
        color: RoleColor,
    },
    /// Moves a role in the order; the built-in ones stay at their place.
    MoveRole {
        /// Role.
        role_id: RoleId,
        /// Place among the created roles, from the highest; beyond the last
        /// one, it becomes the last one.
        position: Position,
    },
    /// Changes the parent of a role, which stays at its place.
    SetRoleParent {
        /// Role.
        role_id: RoleId,
        /// New parent.
        parent_id: RoleId,
        /// Identifier of the `impact` agreed to, told by
        /// `confirmation_required`; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        confirmed: Option<ImpactId>,
    },
    /// Gives a right to a role, or takes it back.
    SetRoleRight {
        /// Role.
        role_id: RoleId,
        /// Right.
        right: ServerRight,
        /// Given by the role itself, or not.
        state: RightState,
    },
    /// Deletes a role: its children go to its parent, those who had it lose
    /// it (F596).
    DeleteRole {
        /// Role.
        role_id: RoleId,
        /// Identifier of the `impact` agreed to, told by
        /// `confirmation_required`; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        confirmed: Option<ImpactId>,
    },
    /// Gives a role to a member, connected or not (F594).
    GrantRole {
        /// Member.
        user_id: UserId,
        /// Role.
        role_id: RoleId,
    },
    /// Takes a role back from a member, connected or not (F594).
    RevokeRole {
        /// Member.
        user_id: UserId,
        /// Role.
        role_id: RoleId,
    },
}

/// Message of the server of protocol 17, tagged by the `type` field; carried
/// by `ServerMessage::Roles`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RoleEvent {
    /// The roles, or what the session may do, changed: it replaces what the
    /// session knew of them.
    RolesChanged {
        /// Roles as the session sees them.
        roles: RolesView,
    },
    /// Members have other roles, or their highest one changed, or what
    /// protects them, sent to those who know them: whoever only reads them has
    /// the role shown with their name, alone (F602). The same whether they are
    /// connected, away or invisible.
    MemberRolesChanged {
        /// The members, 40 at most.
        members: ChangedMembers,
    },
}
