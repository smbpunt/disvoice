//! An invisible member in voice (T106, F286), against a real server, seen
//! by a member and by an admin alike: `online` from before their
//! `voice_joined` to after their `voice_left`, through a change of channel,
//! a move by an admin, a dropped connection and a replaced session.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use common::{Client, config_with_admin};
use disvoice_client_core::Role;
use disvoice_protocol::{ClientMessage, DisconnectReason, ServerMessage, Status, VoiceLeaveReason};
use disvoice_server::RunningServer;
use files_common::Session;
use profile_common::{
    TWO_VOICES, disconnected, fence, fetch_profile, is_connected, is_voice_joined, join_voice,
    presences, role_changes, set_status, status_changed, until_each, voice_left_of,
};
use storage_common::start_server;
use tempfile::TempDir;

/// A server with two voice channels, an admin and a member watching.
struct Room {
    server: RunningServer,
    _data: TempDir,
    admin: Session,
    alice: Session,
}

impl Room {
    async fn open() -> Self {
        let data = tempfile::tempdir().unwrap();
        let admin_client = Client::new();
        let config = config_with_admin(&admin_client, TWO_VOICES);
        let (server, _clock) = start_server(config, data.path()).await;
        let address = server.local_addr();
        let admin = Session::open(address, &admin_client, "admin").await;
        let alice = Session::open(address, &Client::new(), "alice").await;
        let mut room = Self {
            server,
            _data: data,
            admin,
            alice,
        };
        // The admin has heard alice arrive.
        let alice_id = room.alice.user_id;
        room.admin
            .wait_for(|m| is_connected(m, alice_id, Status::Online))
            .await;
        room
    }

    async fn invisible(&self, client: &Client) -> Session {
        let address = self.server.local_addr();
        Session::open_as(address, client, "bob", Status::Invisible).await
    }

    fn observers(&mut self) -> [&mut Session; 2] {
        [&mut self.alice, &mut self.admin]
    }
}

/// An invisible member appears `online` before their `voice_joined`, their
/// status shown changes while seated, and they disappear after their
/// `voice_left`.
#[tokio::test]
async fn an_invisible_member_is_seen_online_in_voice() {
    let mut room = Room::open().await;
    let mut bob = room.invisible(&Client::new()).await;
    let bob_id = bob.user_id;
    assert_eq!(bob.ask(join_voice(&bob, "salon")).await.0, Ok(()));
    let all = until_each(&mut room.observers(), |m| is_voice_joined(m, bob_id)).await;
    for seen in &all {
        let [.., connected, _joined] = seen.as_slice() else {
            panic!("{seen:?}")
        };
        assert!(is_connected(connected, bob_id, Status::Online), "{seen:?}");
        assert_eq!(presences(seen).len(), 1, "{seen:?}");
    }

    let steps = [
        (Status::Away, vec![status_changed(bob_id, Status::Away)]),
        (
            Status::DoNotDisturb,
            vec![status_changed(bob_id, Status::DoNotDisturb)],
        ),
        (
            Status::Invisible,
            vec![status_changed(bob_id, Status::Online)],
        ),
        (Status::Online, vec![]),
        (Status::Invisible, vec![]),
    ];
    for (status, expected) in steps {
        assert_eq!(set_status(&mut bob, status).await.0, Ok(()));
        let all = fence(&mut bob, &mut room.observers()).await;
        for seen in &all {
            assert_eq!(presences(seen), expected, "{status:?}");
        }
    }

    assert_eq!(bob.ask(ClientMessage::LeaveVoice).await.0, Ok(()));
    let all = until_each(&mut room.observers(), |m| *m == disconnected(bob_id)).await;
    for seen in &all {
        let [.., left, _gone] = seen.as_slice() else {
            panic!("{seen:?}")
        };
        assert_eq!(voice_left_of(left, bob_id), Some(VoiceLeaveReason::Left));
    }
    room.server.shutdown().await;
}

/// An invisible member who changes channel, then is moved by an admin,
/// stays: neither `user_disconnected` nor `user_connected`.
#[tokio::test]
async fn an_invisible_member_who_changes_channel_stays() {
    let mut room = Room::open().await;
    let mut bob = room.invisible(&Client::new()).await;
    let bob_id = bob.user_id;
    assert_eq!(bob.ask(join_voice(&bob, "salon")).await.0, Ok(()));
    until_each(&mut room.observers(), |m| is_voice_joined(m, bob_id)).await;

    assert_eq!(bob.ask(join_voice(&bob, "jeux")).await.0, Ok(()));
    let all = fence(&mut bob, &mut room.observers()).await;
    for seen in &all {
        assert!(presences(seen).is_empty(), "{seen:?}");
        assert!(seen.iter().any(|m| is_voice_joined(m, bob_id)), "{seen:?}");
    }

    let channel_id = room.admin.channel("salon");
    let order = ClientMessage::MoveVoice {
        user_id: bob_id,
        channel_id,
    };
    let (moved, mut by_admin) = room.admin.ask(order).await;
    assert_eq!(moved, Ok(()));
    let all = fence(&mut bob, &mut room.observers()).await;
    by_admin.extend(all[1].iter().cloned());
    for seen in [&all[0], &by_admin] {
        assert!(presences(seen).is_empty(), "{seen:?}");
        assert!(seen.iter().any(|m| is_voice_joined(m, bob_id)), "{seen:?}");
    }
    let read = fetch_profile(&mut room.alice, bob_id).await.unwrap();
    assert_eq!(read.status, Some(Status::Online));
    room.server.shutdown().await;
}

/// An invisible member in voice whose connection drops leaves voice, then
/// disappears, once.
#[tokio::test]
async fn an_invisible_member_whose_connection_drops_in_voice() {
    let mut room = Room::open().await;
    let mut bob = room.invisible(&Client::new()).await;
    let bob_id = bob.user_id;
    assert_eq!(bob.ask(join_voice(&bob, "salon")).await.0, Ok(()));
    until_each(&mut room.observers(), |m| is_voice_joined(m, bob_id)).await;
    drop(bob);
    let all = until_each(&mut room.observers(), |m| *m == disconnected(bob_id)).await;
    for seen in &all {
        let [.., left, _gone] = seen.as_slice() else {
            panic!("{seen:?}")
        };
        let reason = voice_left_of(left, bob_id);
        assert_eq!(reason, Some(VoiceLeaveReason::Disconnected));
    }
    // Nothing more about bob.
    let mut carol = Session::open(room.server.local_addr(), &Client::new(), "carol").await;
    let all = fence(&mut carol, &mut room.observers()).await;
    for seen in &all {
        assert!(!seen.contains(&disconnected(bob_id)), "{seen:?}");
    }
    room.server.shutdown().await;
}

/// An invisible session in voice replaced by a new invisible session: the
/// old seat is left, then the member disappears for the others, once; the
/// new session is not in voice.
#[tokio::test]
async fn an_invisible_session_replaced_in_voice_leaves_then_disappears() {
    let mut room = Room::open().await;
    let bob_client = Client::new();
    let mut old = room.invisible(&bob_client).await;
    let bob_id = old.user_id;
    assert_eq!(old.ask(join_voice(&old, "salon")).await.0, Ok(()));
    until_each(&mut room.observers(), |m| is_voice_joined(m, bob_id)).await;
    let mut new = room.invisible(&bob_client.twin()).await;
    let reason = DisconnectReason::SessionReplaced;
    old.wait_for(|m| *m == ServerMessage::Disconnected { reason })
        .await;
    drop(old);
    let all = until_each(&mut room.observers(), |m| *m == disconnected(bob_id)).await;
    for seen in &all {
        let [.., left, _gone] = seen.as_slice() else {
            panic!("{seen:?}")
        };
        assert!(voice_left_of(left, bob_id).is_some(), "{seen:?}");
    }
    let all = fence(&mut new, &mut room.observers()).await;
    for seen in &all {
        assert!(presences(seen).is_empty(), "{seen:?}");
    }
    let read = fetch_profile(&mut room.admin, bob_id).await.unwrap();
    assert_eq!(read.status, None);
    room.server.shutdown().await;
}

/// The role of an invisible member changes for everyone, in voice or out of
/// it, where the message says nothing of them being there; back in voice, they
/// are announced with their new role.
#[tokio::test]
async fn the_role_of_an_invisible_member_changes_for_everyone() {
    let mut room = Room::open().await;
    let mut bob = room.invisible(&Client::new()).await;
    let bob_id = bob.user_id;
    assert_eq!(bob.ask(join_voice(&bob, "salon")).await.0, Ok(()));
    until_each(&mut room.observers(), |m| is_voice_joined(m, bob_id)).await;
    let promote = common::roles::set_role(bob_id, Role::Admin);
    let (promoted, mut by_admin) = room.admin.ask(promote).await;
    assert_eq!(promoted, Ok(()));
    let all = fence(&mut bob, &mut room.observers()).await;
    by_admin.extend(all[1].iter().cloned());
    let changed = common::roles::role_changed(bob_id, Role::Admin);
    for seen in [&all[0], &by_admin] {
        assert_eq!(
            role_changes(seen),
            std::slice::from_ref(&changed),
            "{seen:?}"
        );
    }

    assert_eq!(bob.ask(ClientMessage::LeaveVoice).await.0, Ok(()));
    until_each(&mut room.observers(), |m| *m == disconnected(bob_id)).await;
    let demote = common::roles::set_role(bob_id, Role::Member);
    let (demoted, mut by_admin) = room.admin.ask(demote).await;
    assert_eq!(demoted, Ok(()));
    let own = bob.wait_for(common::roles::changes_roles).await;
    let back = common::roles::role_changed(bob_id, Role::Member);
    assert_eq!(own, back);
    let all = fence(&mut bob, &mut room.observers()).await;
    by_admin.extend(all[1].iter().cloned());
    for seen in [&all[0], &by_admin] {
        assert_eq!(role_changes(seen), std::slice::from_ref(&back), "{seen:?}");
        let present = |m: &ServerMessage| matches!(m, ServerMessage::UserConnected { .. });
        assert!(!seen.iter().any(present), "{seen:?}");
    }

    assert_eq!(bob.ask(join_voice(&bob, "salon")).await.0, Ok(()));
    let all = until_each(&mut room.observers(), |m| is_voice_joined(m, bob_id)).await;
    for seen in &all {
        let announced = seen.iter().find_map(|m| match m {
            ServerMessage::UserConnected { user } if user.user_id == bob_id => {
                Some(Role::of(&user.standing))
            }
            _ => None,
        });
        assert_eq!(announced, Some(Role::Member), "{seen:?}");
    }
    room.server.shutdown().await;
}
