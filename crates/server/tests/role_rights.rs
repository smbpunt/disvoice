//! The rights that a role gives (F598, F600), against a real server: each
//! opens its own gestures, whoever has one does not act on whoever is higher,
//! and no refusal tells whether they are there.

mod common;
mod files_common;
mod last_seen_common;
mod members_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;

use common::roles::{grant, new_role, set_role};
use common::{Client, config_with_admin};
use disvoice_client_core::Role;
use disvoice_protocol::{
    CategoryId, ChannelAudience, ChannelName, ChannelType, ClientMessage, ErrorCode, MessageId,
    ProfileRequest, RoleColor, RoleName, RoleRequest, ServerName, ServerRight, Status, UserId,
};
use files_common::Session;
use last_seen_common::World;
use members_common::{ask_bans, ask_offline};
use profile_common::{TWO_VOICES, is_voice_joined, join_voice, nickname};
use role_common::{FIRST_CREATED, answers, gestures};

/// A role that gives nothing: whoever only gives roles may give it.
const PLAIN: u64 = FIRST_CREATED;
/// The next one.
const HOLDER: u64 = PLAIN + 1;

/// The rights that a gesture against someone needs, in the order of the roles
/// that give them.
const AGAINST_SOMEONE: [ServerRight; 4] = [
    ServerRight::ManageMembers,
    ServerRight::ModerateVoice,
    ServerRight::ModerateMessages,
    ServerRight::GiveRoles,
];

async fn world() -> World {
    let admin = Client::new();
    let config = config_with_admin(&admin, TWO_VOICES);
    let mut world = World::open_with(config, admin, tempfile::tempdir().unwrap()).await;
    for request in new_role(PLAIN, &[]) {
        world.does(request).await;
    }
    world
}

/// One member for each of these rights.
async fn holders(world: &mut World, rights: &[ServerRight]) -> Vec<(ServerRight, Session)> {
    let mut holders = Vec::new();
    for (role, right) in (HOLDER..).zip(rights) {
        holders.push((*right, world.holder(role, &[*right]).await));
    }
    holders
}

async fn says(session: &mut Session) -> MessageId {
    let general = session.channel("général");
    session
        .send(general, Some("bonjour"), &[])
        .await
        .unwrap()
        .id
}

/// What is done to the server, with the right it needs; `None`: for the admins.
fn on_the_server(seen: &Session) -> Vec<(Option<ServerRight>, ClientMessage)> {
    let channel_id = seen.channel("général");
    let name = ChannelName::new("nouveau").unwrap();
    let create = ClientMessage::CreateChannel {
        category_id: None::<CategoryId>,
        name: name.clone(),
        channel_type: ChannelType::Text,
    };
    let audience = ChannelAudience::Everyone;
    let role = RoleRequest::CreateRole {
        name: RoleName::new("autre").unwrap(),
        color: RoleColor::Pink,
        parent_id: common::roles::role_id(common::roles::EVERYONE),
    };
    let named = ServerName::new("Autre").unwrap();
    vec![
        (Some(ServerRight::ManageChannels), create),
        (
            None,
            ClientMessage::SetChannelAudience {
                channel_id,
                audience,
            },
        ),
        (None, ClientMessage::SetServerName { name: named }),
        (None, ClientMessage::Roles(role)),
        (Some(ServerRight::ManageMembers), ask_bans(None, None)),
    ]
}

/// F598: whoever has one right does what it opens, against someone without any,
/// and is refused all the rest.
#[tokio::test]
async fn each_right_opens_its_own_gestures() {
    let mut world = world().await;
    let mut holders = holders(&mut world, &ServerRight::ALL).await;
    for (number, (right, holder)) in holders.iter_mut().enumerate() {
        let name = format!("cible{number}");
        let mut target = world.enter(&Client::new(), &name, Status::Online).await;
        target.ask(join_voice(&target, "salon")).await.0.unwrap();
        let (user, message) = (target.user_id, says(&mut target).await);
        world.admin.wait_for(|m| is_voice_joined(m, user)).await;
        let on_someone = gestures((user, message), PLAIN).into_iter();
        let on_someone = on_someone.map(|(needed, request)| (Some(needed), request));
        for (needed, request) in on_someone.chain(on_the_server(holder)) {
            let expected = if needed == Some(*right) {
                Ok(())
            } else {
                Err(ErrorCode::Forbidden)
            };
            let answer = holder.ask(request.clone()).await.0;
            assert_eq!(answer, expected, "{right:?}: {request:?}");
        }
        // F584: the members gone, for whoever acts on them or gives them roles.
        let reads = matches!(right, ServerRight::ManageMembers | ServerRight::GiveRoles);
        let expected = if reads {
            Ok(())
        } else {
            Err(ErrorCode::Forbidden)
        };
        let answer = holder.ask(ask_offline(None, None)).await.0;
        assert_eq!(answer, expected, "{right:?}");
    }
    world.server.shutdown().await;
}

/// What the holder of each right is answered against someone, connected, then
/// invisible, then gone.
async fn answers_to(
    world: &mut World,
    holders: &mut [(ServerRight, Session)],
    (client, name): (&Client, &str),
    message: MessageId,
) -> Vec<Vec<Result<(), ErrorCode>>> {
    let mut found = Vec::new();
    for status in [Some(Status::Online), Some(Status::Invisible), None] {
        let session = match status {
            Some(status) => Some(world.enter(client, name, status).await),
            None => None,
        };
        let user = target_of(world, session.as_ref(), name).await;
        let mut answered = Vec::new();
        for (right, holder) in &mut *holders {
            let mut asked = gestures((user, message), PLAIN);
            asked.retain(|(needed, _)| needed == right);
            let asked = asked.into_iter().map(|(_, request)| request);
            answered.extend(answers(holder, asked).await);
        }
        found.push(answered);
        if let Some(session) = session {
            // Invisible, the others are not told that they leave.
            drop(session);
            settled(world, user).await;
        }
    }
    found
}

/// The identifier of someone, connected or not.
async fn target_of(world: &mut World, session: Option<&Session>, name: &str) -> UserId {
    match session {
        Some(session) => session.user_id,
        None => {
            let page = members_common::offline_page(&mut world.admin, Some(name), None);
            page.await.unwrap().rows[0].user_id
        }
    }
}

/// Waits until the server knows that they are gone.
async fn settled(world: &mut World, user: UserId) {
    while members_common::last_seen(&mut world.admin, user)
        .await
        .is_none()
    {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

/// F594, F598: an admin is refused to every right, with the same answer
/// connected, invisible or gone.
#[tokio::test]
async fn nobody_acts_on_an_admin_nor_learns_where_they_are() {
    let mut world = world().await;
    let mut holders = holders(&mut world, &AGAINST_SOMEONE).await;
    let client = Client::new();
    let mut chief = world.enter(&client, "chef", Status::Online).await;
    let (user, message) = (chief.user_id, says(&mut chief).await);
    world.does(set_role(user, Role::Admin)).await;
    drop(chief);
    settled(&mut world, user).await;
    let found = answers_to(&mut world, &mut holders, (&client, "chef"), message).await;
    assert_eq!(found, vec![vec![Err(ErrorCode::Forbidden); 8]; 3]);
    world.server.shutdown().await;
}

/// F598: whoever manages the members does not act on another who does, there
/// or not; moderating the voice and the messages stays possible.
#[tokio::test]
async fn whoever_manages_the_members_is_protected_from_their_peers() {
    let mut world = world().await;
    let mut manager = world.holder(HOLDER, &[ServerRight::ManageMembers]).await;
    let client = Client::new();
    let peer = world.enter(&client, "pair", Status::Online).await;
    let user = peer.user_id;
    world.does(grant(user, HOLDER)).await;
    let asked = |user| {
        let message = MessageId::new(1).unwrap();
        let asked = gestures((user, message), PLAIN).into_iter();
        let asked = asked.filter(|(needed, _)| *needed == ServerRight::ManageMembers);
        asked.map(|(_, request)| request).collect::<Vec<_>>()
    };
    let refused = vec![Err(ErrorCode::Forbidden); 3];
    assert_eq!(answers(&mut manager, asked(user)).await, refused);
    world.close(peer).await;
    assert_eq!(answers(&mut manager, asked(user)).await, refused);
    // What is their own needs no right: their nickname.
    let own = ProfileRequest::SetNickname {
        user_id: manager.user_id,
        nickname: nickname("gérant"),
    };
    assert_eq!(manager.ask(ClientMessage::Profile(own)).await.0, Ok(()));
    // An admin still acts on both.
    let own = manager.user_id;
    world.does(ClientMessage::Kick { user_id: own }).await;
    world.server.shutdown().await;
}

/// F598: against a member, an invisible one answers like one who is gone.
#[tokio::test]
async fn an_invisible_member_answers_like_one_who_is_gone() {
    let mut world = world().await;
    let rights = [ServerRight::ManageMembers, ServerRight::ModerateVoice];
    let mut holder = world.holder(HOLDER, &rights).await;
    let client = Client::new();
    let salon = holder.channel("salon");
    let asked = |user_id| {
        [
            ClientMessage::Kick { user_id },
            ClientMessage::RemoveFromVoice { user_id },
            ClientMessage::MoveVoice {
                user_id,
                channel_id: salon,
            },
            ClientMessage::ServerMute {
                user_id,
                state: disvoice_protocol::ServerMute::Muted,
            },
        ]
    };
    let hidden = world.enter(&client, "caché", Status::Invisible).await;
    let user = hidden.user_id;
    let invisible = answers(&mut holder, asked(user)).await;
    drop(hidden);
    settled(&mut world, user).await;
    let gone = answers(&mut holder, asked(user)).await;
    let mut expected = vec![Err(ErrorCode::InvalidState); 4];
    expected[0] = Err(ErrorCode::NotFound);
    assert_eq!(gone, expected);
    assert_eq!(invisible, gone);
    world.server.shutdown().await;
}

/// F600: whoever moderates the voice acts neither in nor towards a channel
/// they do not see; those who are there answer like someone out of voice, and
/// the channel like one that does not exist.
#[tokio::test]
async fn the_voice_is_moderated_where_it_is_seen() {
    let mut world = world().await;
    let mut holder = world.holder(HOLDER, &[ServerRight::ModerateVoice]).await;
    let mut target = world.enter(&Client::new(), "cible", Status::Online).await;
    let (salon, jeux) = (holder.channel("salon"), holder.channel("jeux"));
    let user_id = target.user_id;
    world
        .does(ClientMessage::SetChannelAudience {
            channel_id: jeux,
            audience: ChannelAudience::Admins,
        })
        .await;
    target.ask(join_voice(&target, "salon")).await.0.unwrap();
    let to = |channel_id| ClientMessage::MoveVoice {
        user_id,
        channel_id,
    };
    let (hidden, _) = holder.ask(to(jeux)).await;
    let unknown = disvoice_protocol::ChannelId::new(999).unwrap();
    assert_eq!(hidden, Err(ErrorCode::NotFound));
    assert_eq!(hidden, holder.ask(to(unknown)).await.0);
    // An admin moves them there: a guest (F110).
    world.does(to(jeux)).await;
    let out = answers(
        &mut holder,
        [
            to(salon),
            ClientMessage::RemoveFromVoice { user_id },
            ClientMessage::ServerMute {
                user_id,
                state: disvoice_protocol::ServerMute::Muted,
            },
        ],
    );
    assert_eq!(out.await, vec![Err(ErrorCode::InvalidState); 3]);
    world.does(to(salon)).await;
    let back = ClientMessage::RemoveFromVoice { user_id };
    assert_eq!(holder.ask(back).await.0, Ok(()));
    world.server.shutdown().await;
}

/// F598: whoever manages the channels does not touch one they do not see: it
/// answers like one that does not exist.
#[tokio::test]
async fn the_channels_are_managed_where_they_are_seen() {
    let mut world = world().await;
    let mut holder = world.holder(HOLDER, &[ServerRight::ManageChannels]).await;
    let (salon, jeux) = (holder.channel("salon"), holder.channel("jeux"));
    let rename = |channel_id| ClientMessage::RenameChannel {
        channel_id,
        name: ChannelName::new("renommé").unwrap(),
    };
    let audience = ChannelAudience::Admins;
    let hide = ClientMessage::SetChannelAudience {
        channel_id: jeux,
        audience,
    };
    world.does(hide).await;
    assert_eq!(holder.ask(rename(salon)).await.0, Ok(()));
    let hidden = [
        rename(jeux),
        ClientMessage::DeleteChannel { channel_id: jeux },
    ];
    let refused = vec![Err(ErrorCode::NotFound); 2];
    assert_eq!(answers(&mut holder, hidden).await, refused);
    world.does(rename(jeux)).await;
    // A role that gives nothing more changes nothing.
    world.does(grant(holder.user_id, PLAIN)).await;
    assert_eq!(holder.ask(rename(jeux)).await.0, Err(ErrorCode::NotFound));
    world.server.shutdown().await;
}
