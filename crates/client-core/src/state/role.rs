//! What the interface shows of the roles until it has a page for them (T272):
//! an admin, or not. The roles themselves are those of protocol 17; what they
//! allow is read in `rights.rs`, never from here.

use disvoice_protocol::{Access, Protection, RoleKind, RoleRequest, RolesView, Standing, UserId};
#[cfg(feature = "share")]
use disvoice_protocol::{RoleEvent, ServerMessage};

use super::ServerState;

/// Admin, or any other role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// Whoever is not an admin.
    Member,
    /// Has every right.
    Admin,
}

impl Role {
    /// That of a member, from what the server tells of them.
    pub fn of(standing: &Standing) -> Self {
        if standing.has(Protection::Admin) {
            Self::Admin
        } else {
            Self::Member
        }
    }

    /// Mine, from the roles as the server tells me them.
    pub fn mine(roles: &RolesView) -> Self {
        match roles.access {
            Access::Admin { .. } => Self::Admin,
            Access::Member { .. } => Self::Member,
        }
    }

    /// The request that makes `user_id` an admin, or no longer one; `None` if
    /// the server told no admin role.
    pub(crate) fn request(self, user_id: UserId, roles: &RolesView) -> Option<RoleRequest> {
        let mut known = roles.list.as_slice().iter();
        let role_id = known.find(|role| role.kind == RoleKind::Admin)?.id;
        Some(match self {
            Self::Admin => RoleRequest::GrantRole { user_id, role_id },
            Self::Member => RoleRequest::RevokeRole { user_id, role_id },
        })
    }
}

impl ServerState {
    /// Am I an admin?
    pub fn role(&self) -> Role {
        Role::mine(&self.roles)
    }

    /// The request that gives this role to `user`.
    #[cfg(feature = "share")]
    pub(crate) fn role_request(&self, user: UserId, role: Role) -> Option<RoleRequest> {
        role.request(user, &self.roles)
    }

    /// Does this message tell me my roles, changed or not?
    #[cfg(feature = "share")]
    pub(crate) fn tells_my_roles(&self, message: &ServerMessage) -> bool {
        let ServerMessage::Roles(event) = message else {
            return false;
        };
        match event {
            RoleEvent::RolesChanged { .. } => true,
            RoleEvent::MemberRolesChanged { members } => {
                let mut told = members.as_slice().iter();
                told.any(|member| member.user_id == self.me)
            }
        }
    }
}

#[cfg(any(test, feature = "measure"))]
pub(crate) mod fixtures;
