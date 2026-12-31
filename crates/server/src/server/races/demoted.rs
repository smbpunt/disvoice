//! An admin demoted while they act: the request was accepted from an admin
//! and waited, the write finds a member.

use disvoice_protocol::{
    BanDuration, ConfigRequest, ConfigRevision, ConfigText, DeletionPolicy, OutgoingContent,
    RoleRequest, ServerMute, ServerName,
};

use super::*;
use crate::layout::LayoutEdit;
use crate::moderation::AdminKeys;
use crate::rights::fixtures;
use crate::server_info::{LayoutStore, SettingsStore};

/// What an admin does to `message_id`, to its author, to the channels and to
/// the server, `toml` applied on this revision.
fn admin_requests(
    (message_id, user_id): (MessageId, UserId),
    base_revision: ConfigRevision,
    toml: String,
) -> [ClientMessage; 8] {
    [
        ClientMessage::DeleteMessage { message_id },
        ClientMessage::DeleteChannel {
            channel_id: channel(CHAT),
        },
        ClientMessage::Ban {
            user_id,
            duration: BanDuration::Permanent,
        },
        ClientMessage::Kick { user_id },
        ClientMessage::ServerMute {
            user_id,
            state: ServerMute::Muted,
        },
        ClientMessage::Roles(RoleRequest::GrantRole {
            user_id,
            role_id: fixtures::id(fixtures::ADMIN),
        }),
        ClientMessage::SetServerName {
            name: ServerName::new("Pris").unwrap(),
        },
        ClientMessage::Config(ConfigRequest::ApplyConfig {
            toml: ConfigText::new(toml).unwrap(),
            base_revision,
            deletions: DeletionPolicy::Allow,
        }),
    ]
}

/// T265: demoted while they delete a message or a channel, ban, kick, mute,
/// give a role, rename the server or apply a configuration: refused, and
/// nothing changed.
#[tokio::test]
async fn a_demoted_admin_changes_nothing() {
    let root = Person::new("root");
    let names = ["c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8"];
    let chiefs = names.map(Person::new);
    let admins: Vec<_> = chiefs.iter().chain([&root]).collect();
    let world = World::new(&admins).await;
    let mut root_session = root.enter(&world.server).await;
    let mut target = Person::new("target").enter(&world.server).await;
    let message_id = say(&mut target, "bonjour").await;
    let config = root_session.get_config().await.unwrap();
    let renamed = configuration(&admins, "admins").replace("\"Test\"", "\"Pris\"");
    let user_id = me(&target);
    let requests = admin_requests((message_id, user_id), config.revision, renamed);
    let mut sessions = Vec::new();
    for chief in &chiefs {
        sessions.push(chief.enter(&world.server).await);
    }
    let state = |db: &mut SqliteStore| (db.server_settings().unwrap().name, db.layout().unwrap());
    let before = world.server.database.call(state).await.unwrap();

    let keys = chiefs.each_ref().map(Person::key);
    let held = world.hold(move |db| {
        for key in &keys {
            db.remove_admin_key(key).unwrap();
        }
    });
    let held = held.await;
    let mut asked = Vec::new();
    for (session, request) in sessions.iter_mut().zip(requests) {
        asked.push(session.send(request).await.unwrap());
    }
    held.release_after(asked.len() as u64).await;
    for ((session, request), name) in sessions.iter_mut().zip(asked).zip(names) {
        let refused = answer(session, request).await;
        assert_eq!(refused, Err(ErrorCode::Forbidden), "{name}");
    }

    let after = world.server.database.call(state).await.unwrap();
    assert_eq!(after, before);
    // Neither banned, nor promoted, nor their message deleted.
    say(&mut target, "toujours là").await;
    let page = target.fetch_history(channel(CHAT), None).await.unwrap();
    assert_eq!(page.messages.len(), 2);
    let powers = world.server.database.call(move |db| db.powers_now(user_id));
    assert!(!powers.await.unwrap().unwrap().is_admin());
    world.server.shutdown().await;
}

/// F114: the message of an admin demoted while it waited is sent, but its
/// `@tous` mentions nobody any more.
#[tokio::test]
async fn a_demoted_admin_no_longer_mentions_everyone() {
    let (root, chief) = (Person::new("root"), Person::new("chief"));
    let world = World::new(&[&root, &chief]).await;
    let alice = Person::new("alice");
    let mut session = chief.enter(&world.server).await;
    drop(alice.enter(&world.server).await);
    say(&mut session, "@tous un").await;
    let key = chief.key();
    let held = world.hold(move |db| db.remove_admin_key(&key).unwrap());
    let held = held.await;
    let content = OutgoingContent::text(MessageBody::new("@tous deux").unwrap());
    let send = ClientMessage::SendMessage {
        channel_id: channel(CHAT),
        content,
        reply_to: None,
    };
    let request = session.send(send).await.unwrap();
    held.release_after(1).await;
    assert_eq!(answer(&mut session, request).await, Ok(()));
    let back = alice.enter(&world.server).await;
    let unread = &back.welcome().server.unread;
    let counts: Vec<_> = unread
        .iter()
        .map(|u| (u.count, u.everyone_mentions))
        .collect();
    assert_eq!(counts, [(2, 1)]);
    world.server.shutdown().await;
}

/// The twin: still an admin when the write runs, the same request is done.
#[tokio::test]
async fn an_admin_who_stays_one_acts() {
    let root = Person::new("root");
    let world = World::new(&[&root]).await;
    let mut session = root.enter(&world.server).await;
    let held = world.hold(|_| ()).await;
    let delete = ClientMessage::DeleteChannel {
        channel_id: channel(CHAT),
    };
    let request = session.send(delete).await.unwrap();
    held.release_after(1).await;
    assert_eq!(answer(&mut session, request).await, Ok(()));
    let layout = world.server.database.call(|db| db.layout()).await;
    assert_eq!(layout.unwrap().unwrap().channels.len(), 1);
    world.server.shutdown().await;
}

/// F110: a demoted admin seated in a reserved voice channel leaves it, even if
/// they entered while the demotion waited; they do not come back.
#[tokio::test]
async fn a_demotion_during_an_entry_ends_it() {
    let (root, chief) = (Person::new("root"), Person::new("chief"));
    let world = World::new(&[&root, &chief]).await;
    let mut session = chief.enter(&world.server).await;
    let mut witness = root.enter(&world.server).await;
    let reserve = LayoutEdit::SetChannelAudience {
        channel_id: channel(VOICE),
        audience: disvoice_protocol::ChannelAudience::Admins,
    };
    closed::edit(&world, reserve).await;
    let key = chief.key();
    let held = world
        .hold(move |db| db.remove_admin_key(&key).unwrap())
        .await;
    closed::seat_behind(&mut session, &mut witness).await;
    held.release_after(0).await;
    let left = hear(&mut session, |m| {
        matches!(m, ServerMessage::VoiceLeft { .. })
    })
    .await;
    let expected = ServerMessage::VoiceLeft {
        user_id: me(&session),
        channel_id: channel(VOICE),
        reason: disvoice_protocol::VoiceLeaveReason::Restricted,
    };
    assert_eq!(left, expected);
    let again = ask(&mut session, closed::enter_voice()).await;
    assert_eq!(again, Err(ErrorCode::NotFound));
    world.server.shutdown().await;
}
