//! The roles created, changed and deleted by the admins (F592, F593, F595,
//! F596), against a real server: what each may see of it, and the refusals.

mod common;
mod files_common;
mod last_seen_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;

use common::Client;
use common::roles::{ADMIN, EVERYONE, MEMBER, VISITOR, grant, hide_members, new_role, role_id};
use disvoice_protocol::{
    Access, ClientMessage, ErrorCode, Position, RightState, RoleColor, RoleEvent, RoleName,
    RoleRequest, RolesView, ServerMessage, ServerRight, Status,
};
use files_common::Session;
use last_seen_common::World;
use role_common::{FIRST_CREATED, answers, set_parent, told_of_roles};

fn name(text: &str) -> RoleName {
    RoleName::new(text).unwrap()
}

fn create(text: &str, parent: u64) -> ClientMessage {
    ClientMessage::Roles(RoleRequest::CreateRole {
        name: name(text),
        color: RoleColor::Pink,
        parent_id: role_id(parent),
    })
}

fn rename(role: u64, text: &str) -> ClientMessage {
    ClientMessage::Roles(RoleRequest::RenameRole {
        role_id: role_id(role),
        name: name(text),
    })
}

fn move_role(role: u64, position: u32) -> ClientMessage {
    ClientMessage::Roles(RoleRequest::MoveRole {
        role_id: role_id(role),
        position: Position(position),
    })
}

fn delete(role: u64) -> ClientMessage {
    let role_id = role_id(role);
    ClientMessage::Roles(RoleRequest::DeleteRole {
        role_id,
        confirmed: None,
    })
}

fn right(role: u64, right: ServerRight) -> ClientMessage {
    ClientMessage::Roles(RoleRequest::SetRoleRight {
        role_id: role_id(role),
        right,
        state: RightState::Given,
    })
}

/// The roles as `roles_changed` last tells them.
async fn next_roles(session: &mut Session) -> RolesView {
    let changes =
        |m: &ServerMessage| matches!(m, ServerMessage::Roles(RoleEvent::RolesChanged { .. }));
    match session.wait_for(changes).await {
        ServerMessage::Roles(RoleEvent::RolesChanged { roles }) => roles,
        other => unreachable!("{other:?}"),
    }
}

/// Identifiers of the roles, the highest first.
fn order(roles: &RolesView) -> Vec<u64> {
    let list = roles.list.as_slice().iter();
    list.map(|role| role.id.get()).collect()
}

/// F593, F595, F597: a new server has the built-in roles and Membre; what an
/// admin changes is told to everybody, its parents and rights to the admins
/// alone.
#[tokio::test]
async fn the_changes_are_told_to_everybody_the_settings_to_the_admins() {
    let mut world = World::open().await;
    let mut bob = world.enter(&Client::new(), "bob", Status::Online).await;
    assert_eq!(order(&bob.server.roles), [ADMIN, MEMBER, VISITOR, EVERYONE]);
    world.does(create("Modo", MEMBER)).await;
    let (new, expected) = (
        FIRST_CREATED,
        [ADMIN, FIRST_CREATED, MEMBER, VISITOR, EVERYONE],
    );
    let to_admin = {
        let ask = world.admin.ask(rename(new, "Modérateur")).await;
        ask.0.unwrap();
        next_roles(&mut world.admin).await
    };
    assert_eq!(order(&to_admin), expected);
    let Access::Admin { settings } = to_admin.access else {
        panic!("an admin")
    };
    let settings = settings.as_slice();
    let of_new = settings.iter().find(|s| s.role_id == role_id(new)).unwrap();
    assert_eq!(of_new.parent_id, Some(role_id(MEMBER)));

    assert_eq!(order(&next_roles(&mut bob).await), expected);
    let renamed = next_roles(&mut bob).await;
    assert_eq!(renamed.list.as_slice()[1].name, name("Modérateur"));
    assert!(matches!(renamed.access, Access::Member { .. }));
    // A right or a parent: bob, who does not have the role, hears nothing.
    world.does(right(new, ServerRight::ManageGifs)).await;
    world
        .does(set_parent(role_id(new), role_id(EVERYONE)))
        .await;
    let (_, before) = bob.ask(delete(new)).await;
    assert_eq!(told_of_roles(before), []);
    // The order, by its place among the created roles.
    world.does(move_role(new, 9)).await;
    let moved = [ADMIN, MEMBER, FIRST_CREATED, VISITOR, EVERYONE];
    assert_eq!(order(&next_roles(&mut bob).await), moved);
    world.does(delete(new)).await;
    let left = [ADMIN, MEMBER, VISITOR, EVERYONE];
    assert_eq!(order(&next_roles(&mut bob).await), left);
    world.server.shutdown().await;
}

/// F592: refused, a parent that descends from the role, straight or by a
/// detour, with its own code; F593: the built-in roles stay as they are.
#[tokio::test]
async fn what_the_roles_cannot_be_is_refused() {
    let mut world = World::open().await;
    let (a, b, c) = (FIRST_CREATED, FIRST_CREATED + 1, FIRST_CREATED + 2);
    for request in [create("a", EVERYONE), create("b", a), create("c", b)] {
        world.does(request).await;
    }
    let under = |role, parent| set_parent(role_id(role), role_id(parent));
    let refused = |code| Err(code);
    let cases = [
        (under(a, a), refused(ErrorCode::RoleCycle)),
        (under(a, b), refused(ErrorCode::RoleCycle)),
        (under(a, c), refused(ErrorCode::RoleCycle)),
        (under(a, ADMIN), refused(ErrorCode::InvalidState)),
        (under(a, VISITOR), refused(ErrorCode::InvalidState)),
        (under(a, 99), refused(ErrorCode::NotFound)),
        (under(ADMIN, a), refused(ErrorCode::InvalidState)),
        (create("A", EVERYONE), refused(ErrorCode::InvalidState)),
        (create("d", ADMIN), refused(ErrorCode::InvalidState)),
        (rename(b, "MEMBRE"), refused(ErrorCode::InvalidState)),
        (
            right(ADMIN, ServerRight::ManageGifs),
            refused(ErrorCode::InvalidState),
        ),
        (
            right(VISITOR, ServerRight::ManageGifs),
            refused(ErrorCode::InvalidState),
        ),
        (move_role(EVERYONE, 0), refused(ErrorCode::InvalidState)),
        (delete(VISITOR), refused(ErrorCode::InvalidState)),
        (delete(99), refused(ErrorCode::NotFound)),
        (rename(VISITOR, "Invité"), Ok(())),
        (under(c, a), Ok(())),
    ];
    for (request, expected) in cases {
        let found = world.admin.ask(request.clone()).await.0;
        assert_eq!(found, expected, "{request:?}");
    }
    world.server.shutdown().await;
}

/// F592: 50 roles, those of the start included; one more is refused.
#[tokio::test]
async fn the_fifty_first_role_is_refused() {
    let mut world = World::open().await;
    for n in 0..46 {
        world.does(create(&format!("r{n}"), EVERYONE)).await;
    }
    let one_more = world.admin.ask(create("trop", EVERYONE)).await.0;
    assert_eq!(one_more, Err(ErrorCode::InvalidState));
    world.does(delete(FIRST_CREATED)).await;
    world.does(create("place", EVERYONE)).await;
    world.server.shutdown().await;
}

/// F592, F598: the roles are changed by the admins alone, whatever else one
/// may do on the server.
#[tokio::test]
async fn only_the_admins_change_the_roles() {
    let mut world = World::open().await;
    let mut holder = world.holder(FIRST_CREATED, &ServerRight::ALL).await;
    let requests = [
        create("x", EVERYONE),
        rename(MEMBER, "x"),
        ClientMessage::Roles(RoleRequest::SetRoleColor {
            role_id: role_id(MEMBER),
            color: RoleColor::Pink,
        }),
        move_role(MEMBER, 0),
        set_parent(role_id(MEMBER), role_id(FIRST_CREATED)),
        right(MEMBER, ServerRight::ManageMembers),
        delete(MEMBER),
        // Not even told that it does not exist.
        delete(99),
    ];
    let refused = vec![Err(ErrorCode::Forbidden); requests.len()];
    assert_eq!(answers(&mut holder, requests).await, refused);
    world.server.shutdown().await;
}

/// F596: whoever had the role loses it with what it gave; its children keep
/// the rights of its own parent.
#[tokio::test]
async fn a_deleted_role_leaves_its_children_to_its_parent() {
    let mut world = World::open().await;
    world.does(hide_members()).await;
    let (top, middle, low) = (FIRST_CREATED, FIRST_CREATED + 1, FIRST_CREATED + 2);
    let mut requests = new_role(top, &[ServerRight::ManageGifs]);
    requests.extend(new_role(middle, &[ServerRight::ModerateVoice]));
    requests.extend(new_role(low, &[]));
    requests.push(set_parent(role_id(middle), role_id(top)));
    requests.push(set_parent(role_id(low), role_id(middle)));
    for request in requests {
        world.does(request).await;
    }
    let mut child = world.enter(&Client::new(), "enfant", Status::Online).await;
    let mut only = world.enter(&Client::new(), "seul", Status::Online).await;
    world.does(grant(child.user_id, low)).await;
    world.does(grant(only.user_id, middle)).await;
    let both = [ServerRight::ModerateVoice, ServerRight::ManageGifs];
    for session in [&mut child, &mut only] {
        assert_eq!(rights(next_roles(session).await), both);
    }
    world.does(delete(middle)).await;
    let kept = rights(next_roles(&mut child).await);
    assert_eq!(kept, [ServerRight::ManageGifs]);
    assert_eq!(rights(next_roles(&mut only).await), []);
    world.server.shutdown().await;
}

fn rights(roles: RolesView) -> Vec<ServerRight> {
    match roles.access {
        Access::Member { rights, .. } => rights.as_slice().to_vec(),
        Access::Admin { .. } | Access::Unknown => panic!("not an admin"),
    }
}
