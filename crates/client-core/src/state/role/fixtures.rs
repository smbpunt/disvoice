//! What a server says of an admin and of whoever has no role, for the tests.

use disvoice_protocol::{
    ChangedMembers, HeldRoles, MemberStanding, Protections, RoleColor, RoleEvent, RoleId, RoleIds,
    RoleInfo, RoleKind, RoleList, RoleName, RoleSettings, RoleSettingsList, ServerMessage,
    ServerRight, ServerRights,
};

use super::{Access, Protection, Role, RolesView, Standing, UserId};

/// Every built-in role, the highest first.
const BUILT_IN: [(u64, &str, RoleKind); 3] = [
    (1, "Admin", RoleKind::Admin),
    (2, "Visiteur", RoleKind::Visitor),
    (3, "Tout le monde", RoleKind::Everyone),
];

/// The role of an admin, or that of a visitor.
pub(crate) fn role_id(role: Role) -> RoleId {
    let id = match role {
        Role::Admin => 1,
        Role::Member => 2,
    };
    RoleId::new(id).unwrap()
}

/// What everyone reads of someone of this role.
pub(crate) fn standing(role: Role) -> Standing {
    let protections = match role {
        Role::Admin => vec![
            Protection::Admin,
            Protection::ManageMembers,
            Protection::GiveRoles,
        ],
        Role::Member => Vec::new(),
    };
    Standing {
        roles: HeldRoles::new(vec![role_id(role)]).unwrap(),
        protections: Protections::new(protections).unwrap(),
    }
}

/// The roles as the server tells them to someone of this role; whoever is not
/// an admin sees the members, as the starting role « Membre » lets them.
pub(crate) fn roles(role: Role) -> RolesView {
    let settings = BUILT_IN.map(|(id, ..)| RoleSettings {
        role_id: RoleId::new(id).unwrap(),
        parent_id: None,
        rights: ServerRights::new(Vec::new()).unwrap(),
    });
    match role {
        Role::Admin => view(Access::Admin {
            settings: RoleSettingsList::new(settings.to_vec()).unwrap(),
        }),
        Role::Member => roles_with(&[ServerRight::SeeMembers]),
    }
}

/// The roles as the server tells them to someone who only has these rights.
pub(crate) fn roles_with(rights: &[ServerRight]) -> RolesView {
    view(Access::Member {
        rights: ServerRights::new(rights.to_vec()).unwrap(),
        may_give: RoleIds::new(Vec::new()).unwrap(),
    })
}

/// Two roles that an admin created, under Admin in the list.
pub(crate) const RAID: u64 = 10;
pub(crate) const FRIEND: u64 = 11;

/// The same server, where an admin created [`RAID`] and [`FRIEND`].
pub(crate) fn with_created(mut roles: RolesView) -> RolesView {
    let created = [(RAID, "Raid"), (FRIEND, "Ami")].map(|(id, name)| RoleInfo {
        id: RoleId::new(id).unwrap(),
        name: RoleName::new(name).unwrap(),
        color: RoleColor::Gray,
        kind: RoleKind::Custom,
    });
    let mut list = roles.list.as_slice().to_vec();
    list.splice(1..1, created);
    roles.list = RoleList::new(list).unwrap();
    roles
}

/// What the server tells someone with these rights, who may give these of
/// [`RAID`] and [`FRIEND`].
pub(crate) fn giving(rights: &[ServerRight], may_give: &[u64]) -> RolesView {
    let may_give = may_give.iter().map(|id| RoleId::new(*id).unwrap());
    with_created(view(Access::Member {
        rights: ServerRights::new(rights.to_vec()).unwrap(),
        may_give: RoleIds::new(may_give.collect()).unwrap(),
    }))
}

/// What everyone reads of someone who has these roles and protections.
pub(crate) fn holding(roles: &[u64], protections: &[Protection]) -> Standing {
    let roles = roles.iter().map(|id| RoleId::new(*id).unwrap());
    Standing {
        roles: HeldRoles::new(roles.collect()).unwrap(),
        protections: Protections::new(protections.to_vec()).unwrap(),
    }
}

/// These roles are now those of a member.
pub(crate) fn now_holds(user_id: UserId, standing: Standing) -> ServerMessage {
    let members = vec![MemberStanding { user_id, standing }];
    let members = ChangedMembers::new(members).unwrap();
    ServerMessage::Roles(RoleEvent::MemberRolesChanged { members })
}

/// The roles, and what I may do, are now these.
pub(crate) fn told(roles: RolesView) -> ServerMessage {
    ServerMessage::Roles(RoleEvent::RolesChanged { roles })
}

fn view(access: Access) -> RolesView {
    let list = BUILT_IN.map(|(id, name, kind)| RoleInfo {
        id: RoleId::new(id).unwrap(),
        name: RoleName::new(name).unwrap(),
        color: RoleColor::Gray,
        kind,
    });
    RolesView {
        list: RoleList::new(list.to_vec()).unwrap(),
        access,
    }
}

/// My role is now this one.
pub(crate) fn my_role(role: Role) -> ServerMessage {
    told(roles(role))
}

/// The role of a member is now this one, mine or not: when it is mine,
/// [`my_role`] came first.
pub(crate) fn role_of(user_id: UserId, role: Role) -> ServerMessage {
    now_holds(user_id, standing(role))
}

/// The request that gives this role.
#[cfg(feature = "share")]
pub(crate) fn set_role(user_id: UserId, role: Role) -> disvoice_protocol::ClientMessage {
    use disvoice_protocol::{ClientMessage, RoleRequest};
    let role_id = role_id(Role::Admin);
    ClientMessage::Roles(match role {
        Role::Admin => RoleRequest::GrantRole { user_id, role_id },
        Role::Member => RoleRequest::RevokeRole { user_id, role_id },
    })
}
