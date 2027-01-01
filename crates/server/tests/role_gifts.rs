//! Who gives and takes back which role (F594), and what a newcomer and the
//! list of the visitors say of it (F584, F593), against a real server.

mod common;
mod files_common;
mod last_seen_common;
mod members_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;

use common::Client;
use common::roles::{
    ADMIN, EVERYONE, MEMBER, VISITOR, changes_roles, grant, hide_members, new_role, role_id,
};
use disvoice_protocol::{
    Access, ClientMessage, ErrorCode, MemberEvent, MemberFilter, MemberQuery, MemberRequest,
    MemberStanding, Protection, RightState, RoleEvent, RoleId, RoleRequest, ServerMessage,
    ServerRight, Status, UserId,
};
use files_common::Session;
use last_seen_common::World;
use role_common::{FIRST_CREATED, answers, revoke, set_parent, told_of_roles};

/// Roles of a member and what protects them, as this message tells them.
fn told(message: &ServerMessage, user: UserId) -> Option<(Vec<RoleId>, Vec<Protection>)> {
    let ServerMessage::Roles(RoleEvent::MemberRolesChanged { members }) = message else {
        return None;
    };
    let mut members = members.as_slice().iter();
    let MemberStanding { standing, .. } = members.find(|member| member.user_id == user)?;
    let roles = standing.roles.as_slice().to_vec();
    Some((roles, standing.protections.as_slice().to_vec()))
}

/// What `roles_changed` now lets the session do.
async fn next_access(session: &mut Session) -> Access {
    let changes =
        |m: &ServerMessage| matches!(m, ServerMessage::Roles(RoleEvent::RolesChanged { .. }));
    match session.wait_for(changes).await {
        ServerMessage::Roles(RoleEvent::RolesChanged { roles }) => roles.access,
        other => unreachable!("{other:?}"),
    }
}

/// F593, F597: a newcomer is a visitor, without any right nor role to give;
/// their first role replaces it, and the last one gone brings it back.
#[tokio::test]
async fn a_newcomer_is_a_visitor_until_their_first_role() {
    let mut world = World::open().await;
    world.does(hide_members()).await;
    let mut bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let user = bob.user_id;
    let Access::Member { rights, may_give } = &bob.server.roles.access else {
        panic!("a visitor")
    };
    assert!(rights.as_slice().is_empty() && may_give.as_slice().is_empty());
    let me = bob.server.users.iter().find(|u| u.user_id == user).unwrap();
    assert_eq!(me.standing.roles.as_slice(), [role_id(VISITOR)]);

    world.does(grant(user, MEMBER)).await;
    let Access::Member { rights, .. } = next_access(&mut bob).await else {
        panic!("a member")
    };
    assert_eq!(rights.as_slice(), [ServerRight::SeeMembers]);
    let first = bob.wait_for(changes_roles).await;
    assert_eq!(told(&first, user), Some((vec![role_id(MEMBER)], vec![])));
    world.does(revoke(user, MEMBER)).await;
    let last = bob.wait_for(changes_roles).await;
    assert_eq!(told(&last, user), Some((vec![role_id(VISITOR)], vec![])));
    world.server.shutdown().await;
}

/// F594: whoever gives roles without being an admin gives neither Admin, nor a
/// role with a server right they lack, by itself or by its parents, and
/// changes nothing on an admin, on themselves or from another giver.
#[tokio::test]
async fn whoever_gives_roles_gives_no_more_than_they_have() {
    let mut world = World::open().await;
    let rights = [ServerRight::GiveRoles, ServerRight::ManageGifs];
    let mut giver = world.holder(FIRST_CREATED, &rights).await;
    // 6: a right they have; 7: one they lack; 8: nothing, under 7.
    let (weak, strong, child) = (FIRST_CREATED + 1, FIRST_CREATED + 2, FIRST_CREATED + 3);
    let created = new_role(weak, &[ServerRight::ManageGifs]).into_iter();
    let created = created.chain(new_role(strong, &[ServerRight::ManageMembers]));
    let created = created.chain(new_role(child, &[]));
    let other = child + 1;
    for request in created.chain(new_role(other, &[])) {
        world.does(request).await;
    }
    world
        .does(role_common::set_parent(role_id(child), role_id(strong)))
        .await;
    let bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let peer = world.enter(&Client::new(), "pair", Status::Online).await;
    world.does(grant(peer.user_id, FIRST_CREATED)).await;
    world.does(grant(peer.user_id, weak)).await;
    let (user, own, chief) = (bob.user_id, giver.user_id, world.admin.user_id);

    let refused = [
        grant(user, ADMIN),
        grant(user, strong),
        grant(user, child),
        grant(chief, weak),
        revoke(chief, ADMIN),
        grant(own, weak),
        revoke(own, FIRST_CREATED),
        revoke(peer.user_id, weak),
    ];
    let expected = vec![Err(ErrorCode::Forbidden); refused.len()];
    assert_eq!(answers(&mut giver, refused).await, expected);
    let allowed = [
        grant(user, weak),
        // Another giver may receive one, and keeps theirs.
        grant(peer.user_id, other),
        revoke(user, weak),
        grant(user, FIRST_CREATED),
    ];
    assert_eq!(answers(&mut giver, allowed).await, vec![Ok(()); 4]);
    // Now a giver too: out of reach.
    let back = giver.ask(revoke(user, FIRST_CREATED)).await.0;
    assert_eq!(back, Err(ErrorCode::Forbidden));
    world.server.shutdown().await;
}

/// F593: the visitors' role and everybody's are never given nor taken back,
/// even by an admin.
#[tokio::test]
async fn two_roles_are_never_given() {
    let mut world = World::open().await;
    let mut giver = world.holder(FIRST_CREATED, &[ServerRight::GiveRoles]).await;
    let bob = world.enter(&Client::new(), "bob", Status::Online).await;
    for role in [VISITOR, EVERYONE] {
        for session in [&mut giver, &mut world.admin] {
            let asked = [grant(bob.user_id, role), revoke(bob.user_id, role)];
            let refused = vec![Err(ErrorCode::InvalidState); 2];
            assert_eq!(answers(session, asked).await, refused);
        }
    }
    world.server.shutdown().await;
}

/// F594: the last admin keeps their role, even from themselves; with another
/// one, even gone, they give it up.
#[tokio::test]
async fn the_last_admin_stays() {
    let mut world = World::open().await;
    let own = world.admin.user_id;
    let refused = world.admin.ask(revoke(own, ADMIN)).await.0;
    assert_eq!(refused, Err(ErrorCode::InvalidState));
    let bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let user = bob.user_id;
    world.close(bob).await;
    world.does(grant(user, ADMIN)).await;
    world.does(revoke(own, ADMIN)).await;
    let again = world.admin.ask(grant(own, ADMIN)).await.0;
    assert_eq!(again, Err(ErrorCode::Forbidden));
    world.server.shutdown().await;
}

/// F594: a role given to someone invisible is told like to someone gone, and
/// says nothing of where they are.
#[tokio::test]
async fn a_gift_is_told_the_same_to_whoever_is_away() {
    let mut world = World::open().await;
    let mut witness = world.enter(&Client::new(), "témoin", Status::Online).await;
    let gone = world.enter(&Client::new(), "parti", Status::Online).await;
    let absent = gone.user_id;
    world.close(gone).await;
    let hidden = world
        .enter(&Client::new(), "caché", Status::Invisible)
        .await;
    let mut seen = Vec::new();
    for user in [absent, hidden.user_id] {
        world.does(grant(user, MEMBER)).await;
        let message = witness.wait_for(changes_roles).await;
        assert_eq!(told(&message, user), Some((vec![role_id(MEMBER)], vec![])));
        let fence = ClientMessage::Kick { user_id: user };
        let (refused, after) = witness.ask(fence).await;
        assert_eq!(refused, Err(ErrorCode::Forbidden));
        let kinds = after.iter().map(std::mem::discriminant).collect::<Vec<_>>();
        seen.push((kinds, told_of_roles(after)));
    }
    assert_eq!(seen[0], seen[1]);
    world.server.shutdown().await;
}

/// F607: a right that a role gains or loses is worth at once for whoever has
/// the role; the others only hear what protects its holders.
#[tokio::test]
async fn a_right_of_a_role_is_worth_at_once() {
    let mut world = World::open().await;
    let mut holder = world.holder(FIRST_CREATED, &[]).await;
    let mut witness = world.enter(&Client::new(), "témoin", Status::Online).await;
    let rename = |name: &str| profile_common::set_nickname(witness.user_id, name);
    let (first, second) = (rename("un"), rename("deux"));
    assert_eq!(holder.ask(first.clone()).await.0, Err(ErrorCode::Forbidden));
    let right = |state| {
        ClientMessage::Roles(RoleRequest::SetRoleRight {
            role_id: role_id(FIRST_CREATED),
            right: ServerRight::ManageMembers,
            state,
        })
    };
    world.does(right(RightState::Given)).await;
    assert_eq!(holder.ask(first).await.0, Ok(()));
    let user = holder.user_id;
    let heard = witness.wait_for(changes_roles).await;
    let role = vec![role_id(FIRST_CREATED)];
    let protected = vec![Protection::ManageMembers];
    assert_eq!(told(&heard, user), Some((role.clone(), protected)));
    world.does(right(RightState::NotGiven)).await;
    assert_eq!(holder.ask(second).await.0, Err(ErrorCode::Forbidden));
    let heard = witness.wait_for(changes_roles).await;
    assert_eq!(told(&heard, user), Some((role, vec![])));
    // Nothing of what a role gives reaches whoever is not an admin.
    let (_, before) = witness.ask(grant(user, MEMBER)).await;
    assert_eq!(told_of_roles(before), []);
    world.server.shutdown().await;
}

/// F584: with the filter, only whoever was given no role; the total follows
/// what is given.
#[tokio::test]
async fn the_visitors_alone_are_listed() {
    let mut world = World::open().await;
    let mut users = Vec::new();
    for name in ["alice", "bob", "carol"] {
        let session = world.enter(&Client::new(), name, Status::Online).await;
        users.push(session.user_id);
        world.close(session).await;
    }
    assert_eq!(visitors(&mut world).await, (users.clone(), 3));
    world.does(grant(users[1], MEMBER)).await;
    assert_eq!(visitors(&mut world).await, (vec![users[0], users[2]], 2));
    world.does(revoke(users[1], MEMBER)).await;
    assert_eq!(visitors(&mut world).await.1, 3);
    world.server.shutdown().await;
}

/// F616: every offline member who was given a role, whatever others they have,
/// with the search and the total; those of its children were not given it, and
/// a role that does not exist is refused.
#[tokio::test]
async fn those_who_have_a_role_are_listed() {
    let mut world = World::open().await;
    let mut users = Vec::new();
    for name in ["alice", "bob", "alix"] {
        let session = world.enter(&Client::new(), name, Status::Online).await;
        users.push(session.user_id);
        world.close(session).await;
    }
    for request in new_role(FIRST_CREATED, &[]) {
        world.does(request).await;
    }
    let under = set_parent(role_id(FIRST_CREATED), role_id(MEMBER));
    world.does(under).await;
    for (user, role) in [(0, MEMBER), (2, MEMBER), (2, FIRST_CREATED)] {
        world.does(grant(users[user], role)).await;
    }
    world.does(grant(users[1], FIRST_CREATED)).await;
    let of = |role| MemberFilter::Role {
        role_id: role_id(role),
    };
    let members = listed(&mut world, of(MEMBER), None).await;
    assert_eq!(members, (vec![users[0], users[2]], 2));
    let created = listed(&mut world, of(FIRST_CREATED), None).await;
    assert_eq!(created, (vec![users[1], users[2]], 2));
    let found = listed(&mut world, of(FIRST_CREATED), Some("ali")).await;
    assert_eq!(found, (vec![users[2]], 1));
    // Connected, the admin is not among the offline ones.
    assert_eq!(listed(&mut world, of(ADMIN), None).await, (vec![], 0));
    let unknown = world.admin.ask(offline(of(99), None)).await.0;
    assert_eq!(unknown, Err(ErrorCode::NotFound));
    world.server.shutdown().await;
}

fn offline(filter: MemberFilter, text: Option<&str>) -> ClientMessage {
    ClientMessage::Members(MemberRequest::FetchOfflineMembers {
        query: text.map(|text| MemberQuery::new(text).unwrap()),
        filter,
        after: None,
    })
}

/// Identifiers of the visitors gone, in order, and the total announced.
async fn visitors(world: &mut World) -> (Vec<UserId>, u64) {
    listed(world, MemberFilter::Visitors, None).await
}

/// The same, for this filter and this search.
async fn listed(world: &mut World, filter: MemberFilter, text: Option<&str>) -> (Vec<UserId>, u64) {
    world.does(offline(filter, text)).await;
    let page = |m: &ServerMessage| {
        matches!(
            m,
            ServerMessage::Members(MemberEvent::OfflineMembers { .. })
        )
    };
    let ServerMessage::Members(MemberEvent::OfflineMembers { members, total, .. }) =
        world.admin.wait_for(page).await
    else {
        unreachable!()
    };
    let mut users: Vec<_> = members.into_inner().iter().map(|m| m.user_id).collect();
    users.sort();
    (users, total.get())
}
