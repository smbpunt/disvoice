//! Roles in the tests: whoever is not an admin has no role at all, like
//! whoever just arrived, and the channels let everybody do what a member did.

use disvoice_client_core::Role;
use disvoice_protocol::{
    ChangedMembers, ClientMessage, HeldRoles, MemberStanding, Protection, Protections, RightState,
    RoleColor, RoleEvent, RoleId, RoleName, RoleRequest, ServerMessage, ServerRight, Standing,
    UserId,
};

/// The admins, on every new server.
pub const ADMIN: u64 = 1;
/// Whoever was given no role.
pub const VISITOR: u64 = 2;
/// Everybody.
pub const EVERYONE: u64 = 3;
/// The role that exists at the start.
pub const MEMBER: u64 = 4;

/// Role of this identifier.
pub fn role_id(role: u64) -> RoleId {
    RoleId::new(role).unwrap()
}

/// Request that makes someone an admin, or no longer one.
pub fn set_role(user_id: UserId, role: Role) -> ClientMessage {
    let role_id = role_id(ADMIN);
    ClientMessage::Roles(match role {
        Role::Admin => RoleRequest::GrantRole { user_id, role_id },
        Role::Member => RoleRequest::RevokeRole { user_id, role_id },
    })
}

/// What everyone reads of an admin, and of whoever has no role.
pub fn standing(role: Role) -> Standing {
    let (id, protections) = match role {
        Role::Admin => {
            let all = [
                Protection::Admin,
                Protection::ManageMembers,
                Protection::GiveRoles,
            ];
            (ADMIN, all.to_vec())
        }
        Role::Member => (VISITOR, Vec::new()),
    };
    Standing {
        roles: HeldRoles::new(vec![role_id(id)]).unwrap(),
        protections: Protections::new(protections).unwrap(),
    }
}

/// What everyone is told once this only member became an admin, or is no
/// longer one.
pub fn role_changed(user_id: UserId, role: Role) -> ServerMessage {
    let standing = standing(role);
    let members = vec![MemberStanding { user_id, standing }];
    let members = ChangedMembers::new(members).unwrap();
    ServerMessage::Roles(RoleEvent::MemberRolesChanged { members })
}

/// Is it a change of the roles of some members?
pub fn changes_roles(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::Roles(RoleEvent::MemberRolesChanged { .. })
    )
}

/// The requests of an admin that create the role `id`, the next one, under
/// everybody, with these rights.
pub fn new_role(id: u64, rights: &[ServerRight]) -> Vec<ClientMessage> {
    let create = RoleRequest::CreateRole {
        name: RoleName::new(format!("role {id}")).unwrap(),
        color: RoleColor::Green,
        parent_id: role_id(EVERYONE),
    };
    let given = rights.iter().map(|right| RoleRequest::SetRoleRight {
        role_id: role_id(id),
        right: *right,
        state: RightState::Given,
    });
    let requests = [create].into_iter().chain(given);
    requests.map(ClientMessage::Roles).collect()
}

/// Request after which whoever has no role is a visitor, as on a new server
/// (F602): the tests start from one where everybody sees the members.
pub fn hide_members() -> ClientMessage {
    ClientMessage::Roles(RoleRequest::SetRoleRight {
        role_id: role_id(EVERYONE),
        right: ServerRight::SeeMembers,
        state: RightState::NotGiven,
    })
}

/// Request that gives this role.
pub fn grant(user_id: UserId, role: u64) -> ClientMessage {
    let role_id = role_id(role);
    ClientMessage::Roles(RoleRequest::GrantRole { user_id, role_id })
}
