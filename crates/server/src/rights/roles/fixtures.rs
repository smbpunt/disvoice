//! The roles of the tests: those every server starts with, and one for each
//! right of the server.

use disvoice_protocol::{
    ChangedMembers, MemberStanding, RoleColor, RoleEvent, RoleId, RoleKind, RoleName,
    ServerMessage, ServerRight, Standing, UserId,
};

use super::{OwnRights, Role, Roles};
use crate::rights::Powers;

/// The admins.
pub(crate) const ADMIN: u64 = 1;
/// Whoever was given no role.
pub(crate) const VISITOR: u64 = 2;
/// Everybody.
pub(crate) const EVERYONE: u64 = 3;
/// The role there is at the start.
pub(crate) const MEMBER: u64 = 4;

/// Role of this identifier.
pub(crate) fn id(role: u64) -> RoleId {
    RoleId::new(role).unwrap()
}

/// A role created by an admin, with this parent.
pub(crate) fn custom(role: u64, parent: u64, rights: &[ServerRight]) -> Role {
    Role {
        id: id(role),
        name: RoleName::new(format!("r{role}")).unwrap(),
        color: RoleColor::Gray,
        kind: RoleKind::Custom,
        parent: Some(id(parent)),
        rights: OwnRights::of(rights),
    }
}

fn built_in(role: u64, name: &str, kind: RoleKind) -> Role {
    Role {
        name: RoleName::new(name).unwrap(),
        color: match kind {
            RoleKind::Admin => RoleColor::Orange,
            RoleKind::Everyone => RoleColor::White,
            RoleKind::Visitor | RoleKind::Custom => RoleColor::Gray,
        },
        kind,
        parent: None,
        ..custom(role, EVERYONE, &[])
    }
}

/// `between` in the order of the server, with the built-in roles around it.
pub(crate) fn with_built_in(between: Vec<Role>) -> Vec<Role> {
    let mut list = vec![built_in(ADMIN, "Admin", RoleKind::Admin)];
    list.extend(between);
    list.push(built_in(VISITOR, "Visiteur", RoleKind::Visitor));
    list.push(built_in(EVERYONE, "Tout le monde", RoleKind::Everyone));
    list
}

/// The roles of a server that nobody changed, as the migration writes them.
pub(crate) fn initial() -> Vec<Role> {
    let member = Role {
        name: RoleName::new("Membre").unwrap(),
        color: RoleColor::Blue,
        ..custom(MEMBER, EVERYONE, &[ServerRight::SeeMembers])
    };
    with_built_in(vec![member])
}

/// Someone of the tests, by the only role they were given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rank {
    /// None.
    Visitor,
    /// That of the members.
    Member,
    /// That of the admins.
    Admin,
    /// One that gives this right alone.
    With(ServerRight),
}

impl Rank {
    /// Their role; `None` for a visitor.
    pub(crate) fn role(self) -> Option<RoleId> {
        match self {
            Self::Visitor => None,
            Self::Member => Some(id(MEMBER)),
            Self::Admin => Some(id(ADMIN)),
            Self::With(right) => {
                let mut rights = (10..).zip(ServerRight::ALL);
                rights
                    .find(|(_, known)| *known == right)
                    .map(|(role, _)| id(role))
            }
        }
    }
}

/// The initial roles, then one for each right: the first ones have the ranks
/// that they have in a new database, where the powers of the tests may thus be
/// judged.
pub(crate) fn one_per_right() -> Vec<Role> {
    let mut list = initial();
    let rights = (10..).zip(ServerRight::ALL);
    list.extend(rights.map(|(role, right)| custom(role, EVERYONE, &[right])));
    list
}

/// The roles of the tests, given to these users.
pub(crate) fn roles_of(ranks: &[(u64, Rank)]) -> Roles {
    let given = ranks
        .iter()
        .map(|(user, rank)| (UserId::new(*user).unwrap(), rank.role()));
    Roles::new(one_per_right(), given)
}

/// What the only holder of this rank may do.
pub(crate) fn powers(rank: Rank) -> Powers {
    let user = UserId::new(1).unwrap();
    roles_of(&[(1, rank)]).powers_of(user).unwrap()
}

/// What the others read of the only holder of this rank.
pub(crate) fn standing_of(rank: Rank) -> Standing {
    let user = UserId::new(1).unwrap();
    roles_of(&[(1, rank)]).standing_of(user).unwrap()
}

/// `roles_changed`, as this user receives it once the roles are given so.
pub(crate) fn roles_told(ranks: &[(u64, Rank)], user: u64) -> ServerMessage {
    let roles = roles_of(ranks).view_for(UserId::new(user).unwrap());
    let roles = roles.unwrap();
    ServerMessage::Roles(RoleEvent::RolesChanged { roles })
}

/// `member_roles_changed` for these users, who now have these roles.
pub(crate) fn standings_told(ranks: &[(u64, Rank)]) -> ServerMessage {
    let member = |(user, rank): &(u64, Rank)| MemberStanding {
        user_id: UserId::new(*user).unwrap(),
        standing: standing_of(*rank),
    };
    let members = ChangedMembers::new(ranks.iter().map(member).collect()).unwrap();
    ServerMessage::Roles(RoleEvent::MemberRolesChanged { members })
}
