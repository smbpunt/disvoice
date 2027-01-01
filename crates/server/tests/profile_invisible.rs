//! An invisible member out of voice (T106, F286), against a real server,
//! for a member and for an admin alike: read offline by `fetch_profile`,
//! not kicked, their role their own news, banned as usual, counted in the
//! maximum, and what they do is broadcast without a presence. In voice:
//! `profile_invisible_voice.rs`.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use common::settings::OPEN_DEFAULTS;
use common::{Client, config_with_admin};
use disvoice_client_core::Role;
use disvoice_protocol::{
    BanDuration, ClientMessage, DisconnectReason, ErrorCode, PROTOCOL_VERSION, ServerMessage,
    Status,
};
use files_common::Session;
use profile_common::{
    GENERAL, WITH_VOICE, disconnected, fence, fetch_profile, is_voice_joined, join_voice,
    presences, profile_changed, role_changes, set_status, set_tagline,
};
use raw_common::{Raw, Received};
use storage_common::start_server;

/// `fetch_profile` of an invisible member outside voice: `null` for a third
/// and for an admin, as for an offline member; their own status for
/// themselves; `online` for the others once in voice.
#[tokio::test]
async fn the_profile_of_an_invisible_member_reads_offline() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, WITH_VOICE);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let dave_id = dave.user_id;
    drop(dave);
    carol.wait_for(|m| *m == disconnected(dave_id)).await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let bob_id = bob.user_id;
    let offline = fetch_profile(&mut carol, dave_id).await.unwrap();
    for reader in [&mut carol, &mut admin] {
        let read = fetch_profile(reader, bob_id).await.unwrap();
        assert_eq!(read.status, offline.status);
        assert_eq!(read.status, None);
    }
    let own = fetch_profile(&mut bob, bob_id).await.unwrap();
    assert_eq!(own.status, Some(Status::Invisible));
    assert_eq!(bob.ask(join_voice(&bob, "salon")).await.0, Ok(()));
    carol.wait_for(|m| is_voice_joined(m, bob_id)).await;
    let seated = fetch_profile(&mut carol, bob_id).await.unwrap();
    assert_eq!(seated.status, Some(Status::Online));
    let own = fetch_profile(&mut bob, bob_id).await.unwrap();
    assert_eq!(own.status, Some(Status::Invisible));
    server.shutdown().await;
}

/// `kick` of an invisible member outside voice answers `not_found`, as for
/// an offline member, and they stay connected; in voice, they are kicked.
#[tokio::test]
async fn kicking_an_invisible_member_outside_voice_is_not_found() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, WITH_VOICE);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let dave_id = dave.user_id;
    drop(dave);
    admin.wait_for(|m| *m == disconnected(dave_id)).await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let bob_id = bob.user_id;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    fence(&mut carol, &mut [&mut admin, &mut bob]).await;
    let kick = |user_id| ClientMessage::Kick { user_id };
    let (offline, mut by_admin) = admin.ask(kick(dave_id)).await;
    assert_eq!(offline, Err(ErrorCode::NotFound));
    let (hidden, after) = admin.ask(kick(bob_id)).await;
    assert_eq!(hidden, Err(ErrorCode::NotFound));
    by_admin.extend(after);
    let all = fence(&mut carol, &mut [&mut admin, &mut bob]).await;
    by_admin.extend(all[0].iter().cloned());
    for seen in [&by_admin, &all[1]] {
        let [ServerMessage::MessageCreated { .. }] = seen.as_slice() else {
            panic!("nothing but the fence expected: {seen:?}")
        };
    }
    let (still, before) = set_status(&mut bob, Status::Invisible).await;
    assert_eq!(still, Ok(()));
    assert!(before.is_empty(), "{before:?}");
    assert_eq!(bob.ask(join_voice(&bob, "salon")).await.0, Ok(()));
    admin.wait_for(|m| is_voice_joined(m, bob_id)).await;
    assert_eq!(admin.ask(kick(bob_id)).await.0, Ok(()));
    let reason = DisconnectReason::Kicked;
    bob.wait_for(|m| *m == ServerMessage::Disconnected { reason })
        .await;
    server.shutdown().await;
}

/// `ban` of an invisible member disconnects them, without telling the
/// others they were there.
#[tokio::test]
async fn banning_an_invisible_member_disconnects_them() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let bob_id = bob.user_id;
    let ban = ClientMessage::Ban {
        user_id: bob_id,
        duration: BanDuration::Permanent,
    };
    assert_eq!(admin.ask(ban).await.0, Ok(()));
    let banned = bob
        .wait_for(|m| matches!(m, ServerMessage::Disconnected { .. }))
        .await;
    assert!(matches!(
        banned,
        ServerMessage::Disconnected {
            reason: DisconnectReason::Banned { .. }
        }
    ));
    let seen = fence(&mut carol, &mut [&mut admin]).await;
    assert!(presences(&seen[0]).is_empty(), "admin: {seen:?}");
    let seen = fence(&mut admin, &mut [&mut carol]).await;
    assert!(presences(&seen[0]).is_empty(), "member: {seen:?}");
    server.shutdown().await;
}

/// An invisible member who writes or changes their tagline: broadcast, as
/// for an offline member, and still no presence.
#[tokio::test]
async fn what_an_invisible_member_does_is_not_a_presence() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    fence(&mut carol, &mut [&mut admin]).await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let bob_id = bob.user_id;
    assert_eq!(set_tagline(&mut bob, Some("Caché")).await.0, Ok(()));
    let all = fence(&mut bob, &mut [&mut carol, &mut admin]).await;
    for seen in &all {
        assert!(seen.contains(&profile_changed(bob_id)), "{seen:?}");
        assert!(presences(seen).is_empty(), "{seen:?}");
        assert!(matches!(
            seen.last(),
            Some(ServerMessage::MessageCreated { message }) if message.author_id == bob_id
        ));
    }
    server.shutdown().await;
}

/// A session opened invisible replaces an invisible one: the old one is
/// told, the others hear nothing.
#[tokio::test]
async fn an_invisible_session_replaced_stays_hidden() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    fence(&mut carol, &mut [&mut admin]).await;
    let bob_client = Client::new();
    let mut old = Session::open_as(address, &bob_client, "bob", Status::Invisible).await;
    let mut new = Session::open_as(address, &bob_client.twin(), "bob", Status::Invisible).await;
    let reason = DisconnectReason::SessionReplaced;
    old.wait_for(|m| *m == ServerMessage::Disconnected { reason })
        .await;
    drop(old);
    let all = fence(&mut new, &mut [&mut carol, &mut admin]).await;
    for seen in &all {
        assert!(presences(seen).is_empty(), "{seen:?}");
    }
    let listed = new.server.users.iter().map(|user| user.status);
    assert_eq!(
        listed.collect::<Vec<_>>(),
        [Status::Online, Status::Online, Status::Invisible]
    );
    server.shutdown().await;
}

/// The maximum number of users counts the invisible members (S12).
#[tokio::test]
async fn a_full_server_counts_invisible_members() {
    let data = tempfile::tempdir().unwrap();
    let text = format!(
        "name = \"Plein\"\nmax_users = 2\n{GENERAL}\n\
         [network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\naudio_port = 0\n{OPEN_DEFAULTS}"
    );
    let config = disvoice_server::Config::from_toml(&text).unwrap();
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let _alice = Session::open(address, &Client::new(), "alice").await;
    let _bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let mut raw = Raw::open(address).await;
    raw.auth(&Client::new().identity, "carol", PROTOCOL_VERSION)
        .await;
    let refused = raw.error().await;
    assert!(
        matches!(
            refused,
            ServerMessage::Error {
                error: ErrorCode::ServerFull,
                ..
            }
        ),
        "{refused:?}"
    );
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// The roles of an invisible member out of voice and of an offline one: the
/// same message to a member and to the admin, which says nothing of where they
/// are; the invisible member hears it too.
#[tokio::test]
async fn the_role_of_an_invisible_member_is_told_like_one_away() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, GENERAL);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let dave_id = dave.user_id;
    drop(dave);
    carol.wait_for(|m| *m == disconnected(dave_id)).await;
    admin.wait_for(|m| *m == disconnected(dave_id)).await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let bob_id = bob.user_id;
    let mut fencer = Session::open(address, &Client::new(), "erin").await;
    fence(&mut fencer, &mut [&mut carol, &mut admin, &mut bob]).await;

    let mut heard = Vec::new();
    for target in [bob_id, dave_id] {
        let set_role = common::roles::set_role(target, Role::Member);
        let (answer, mut by_admin) = admin.ask(set_role).await;
        assert_eq!(answer, Ok(()));
        let all = fence(&mut fencer, &mut [&mut carol, &mut admin]).await;
        by_admin.extend(all[1].iter().cloned());
        heard.push((target, role_changes(&by_admin), "admin"));
        heard.push((target, role_changes(&all[0]), "member"));
    }
    for (target, changes, who) in &heard {
        let told = common::roles::role_changed(*target, Role::Member);
        assert_eq!(*changes, [told], "{who}");
    }
    let own = bob.wait_for(common::roles::changes_roles).await;
    let expected = common::roles::role_changed(bob_id, Role::Member);
    assert_eq!(own, expected);
    server.shutdown().await;
}
