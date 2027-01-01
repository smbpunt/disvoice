//! What someone is allowed, or who they act on, changed while their request
//! waits behind the change (F594, F598, F592): judged on what is written, not
//! on what they were when they asked.

use disvoice_protocol::{BanDuration, RightState, RoleId, RoleRequest, ServerMute, ServerRight};

use super::closed::enter_voice;
use super::*;
use crate::moderation::AdminKeys;
use crate::rights::fixtures::{EVERYONE, MEMBER, id};

/// The first role an admin creates.
pub(super) const CREATED: u64 = MEMBER + 1;

/// Creates the next role, which gives these rights, and gives it to `user`.
pub(super) async fn give_new(
    root: &mut Connection,
    role: u64,
    user: Option<UserId>,
    rights: &[ServerRight],
) {
    let create = RoleRequest::CreateRole {
        name: disvoice_protocol::RoleName::new(format!("r{role}")).unwrap(),
        color: disvoice_protocol::RoleColor::Pink,
        parent_id: id(EVERYONE),
    };
    assert_eq!(ask(root, ClientMessage::Roles(create)).await, Ok(()));
    for right in rights {
        let given = set_right(role, *right, RightState::Given);
        assert_eq!(ask(root, given).await, Ok(()));
    }
    if let Some(user) = user {
        assert_eq!(ask(root, grant(user, role)).await, Ok(()));
    }
}

fn set_right(role: u64, right: ServerRight, state: RightState) -> ClientMessage {
    ClientMessage::Roles(RoleRequest::SetRoleRight {
        role_id: id(role),
        right,
        state,
    })
}

pub(super) fn grant(user_id: UserId, role: u64) -> ClientMessage {
    let role_id = id(role);
    ClientMessage::Roles(RoleRequest::GrantRole { user_id, role_id })
}

/// F598: the target becomes an admin while others ban, kick or mute them, delete
/// their message or give them a role: refused, and nothing changed.
#[tokio::test]
async fn a_target_promoted_meanwhile_is_left_alone() {
    let root = Person::new("root");
    let world = World::new(&[&root]).await;
    let mut chief = root.enter(&world.server).await;
    let bob = Person::new("bob");
    let mut target = bob.enter(&world.server).await;
    let user_id = me(&target);
    let message_id = say(&mut target, "bonjour").await;
    // In a voice channel that everyone sees: a moderator may mute them (F600).
    assert_eq!(ask(&mut target, enter_voice()).await, Ok(()));
    let requests = [
        ClientMessage::Ban {
            user_id,
            duration: BanDuration::Permanent,
        },
        ClientMessage::Kick { user_id },
        ClientMessage::DeleteMessage { message_id },
        grant(user_id, MEMBER),
        ClientMessage::ServerMute {
            user_id,
            state: ServerMute::Muted,
        },
    ];
    let mut sessions = Vec::new();
    for (role, name) in (CREATED..).zip(["m1", "m2", "m3", "m4", "m5"]) {
        let session = Person::new(name).enter(&world.server).await;
        let rights = [
            ServerRight::ManageMembers,
            ServerRight::ModerateMessages,
            ServerRight::ModerateVoice,
            ServerRight::GiveRoles,
            ServerRight::SeeMembers,
        ];
        give_new(&mut chief, role, Some(me(&session)), &rights).await;
        sessions.push(session);
    }
    let key = bob.key();
    let held = world.hold(move |db| {
        db.add_admin_key(&key, disvoice_protocol::Timestamp(1))
            .unwrap();
    });
    let held = held.await;
    let mut sent = Vec::new();
    for (session, request) in sessions.iter_mut().zip(requests) {
        sent.push(session.send(request).await.unwrap());
    }
    held.release_after(sessions.len() as u64).await;
    for (session, request) in sessions.iter_mut().zip(sent) {
        assert_eq!(answer(session, request).await, Err(ErrorCode::Forbidden));
    }
    say(&mut target, "toujours là").await;
    world.server.shutdown().await;
}

/// F598: the role loses its right while its holder uses it.
#[tokio::test]
async fn a_right_taken_from_the_role_meanwhile_is_gone() {
    let root = Person::new("root");
    let world = World::new(&[&root]).await;
    let mut chief = root.enter(&world.server).await;
    let mut holder = Person::new("holder").enter(&world.server).await;
    let mut target = Person::new("bob").enter(&world.server).await;
    let user_id = me(&target);
    let rights = [ServerRight::ManageMembers, ServerRight::ModerateVoice];
    give_new(&mut chief, CREATED, Some(me(&holder)), &rights).await;
    let held = world.hold(|_| ()).await;
    let take = |right| set_right(CREATED, right, RightState::NotGiven);
    let first = chief.send(take(rights[0])).await.unwrap();
    held.reached(1).await;
    let kick = holder.send(ClientMessage::Kick { user_id }).await.unwrap();
    held.release_after(2).await;
    assert_eq!(answer(&mut chief, first).await, Ok(()));
    assert_eq!(answer(&mut holder, kick).await, Err(ErrorCode::Forbidden));
    assert_eq!(ask(&mut chief, take(rights[1])).await, Ok(()));
    let mute = ClientMessage::ServerMute {
        user_id,
        state: ServerMute::Muted,
    };
    assert_eq!(ask(&mut holder, mute).await, Err(ErrorCode::Forbidden));
    say(&mut target, "toujours là").await;
    world.server.shutdown().await;
}

/// F594: the role gains a right that its giver lacks while they give it.
#[tokio::test]
async fn a_role_grown_meanwhile_is_not_given() {
    let root = Person::new("root");
    let world = World::new(&[&root]).await;
    let mut chief = root.enter(&world.server).await;
    let mut giver = Person::new("giver").enter(&world.server).await;
    let user_id = me(&Person::new("bob").enter(&world.server).await);
    give_new(
        &mut chief,
        CREATED,
        Some(me(&giver)),
        &[ServerRight::GiveRoles],
    )
    .await;
    give_new(&mut chief, CREATED + 1, None, &[]).await;
    let held = world.hold(|_| ()).await;
    let grow = set_right(CREATED + 1, ServerRight::ManageGifs, RightState::Given);
    let grown = chief.send(grow).await.unwrap();
    held.reached(1).await;
    let given = giver.send(grant(user_id, CREATED + 1)).await.unwrap();
    held.release_after(2).await;
    assert_eq!(answer(&mut chief, grown).await, Ok(()));
    assert_eq!(answer(&mut giver, given).await, Err(ErrorCode::Forbidden));
    let own = user_id;
    let roles = world
        .server
        .database
        .call(|db| crate::roles::RolesReader::roles_now(db).unwrap());
    assert!(roles.await.unwrap().is_visitor(own));
    world.server.shutdown().await;
}

/// F592: two admins make each of two roles the parent of the other at once:
/// one of them only.
#[tokio::test]
async fn two_crossed_parents_make_no_loop() {
    let (root, other) = (Person::new("root"), Person::new("other"));
    let world = World::new(&[&root, &other]).await;
    let mut first = root.enter(&world.server).await;
    let mut second = other.enter(&world.server).await;
    let (a, b): (RoleId, RoleId) = (id(CREATED), id(CREATED + 1));
    give_new(&mut first, CREATED, None, &[]).await;
    give_new(&mut first, CREATED + 1, None, &[]).await;
    let under = |role_id, parent_id| {
        ClientMessage::Roles(RoleRequest::SetRoleParent {
            role_id,
            parent_id,
            confirmed: None,
        })
    };
    let held = world.hold(|_| ()).await;
    let one = first.send(under(a, b)).await.unwrap();
    let two = second.send(under(b, a)).await.unwrap();
    held.release_after(2).await;
    let mut found = [
        answer(&mut first, one).await,
        answer(&mut second, two).await,
    ];
    found.sort_by_key(Result::is_err);
    assert_eq!(found, [Ok(()), Err(ErrorCode::RoleCycle)]);
    world.server.shutdown().await;
}
