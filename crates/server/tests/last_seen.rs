//! When a member was last seen (F586), against a real server and its
//! database: every way to leave, both ways between invisible and shown, and
//! nothing at all of what is done while invisible.

mod common;
mod files_common;
mod last_seen_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use common::settings::OPEN_DEFAULTS;
use common::{Client, config_with_admin};
use disvoice_protocol::{
    BanDuration, ClientMessage, DisconnectReason, ErrorCode, ServerMessage, Status, UserId,
};
use disvoice_server::Config;
use last_seen_common::{World, at, date_in, fetch_status};
use profile_common::{
    WITH_VOICE, is_connected, is_voice_joined, join_voice, refused_login, set_status, set_tagline,
    voice_left_of,
};
use storage_common::DAY;

/// The date is that of the connection, then that of the departure, however
/// long after.
#[tokio::test]
async fn a_departure_after_a_long_connection_is_dated() {
    let mut world = World::open().await;
    world.clock.advance_seconds(60);
    let bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let bob_id = bob.user_id;
    world.dated(bob_id, at(60)).await;
    world.clock.advance_seconds(4 * DAY);
    world.close(bob).await;
    world.dated(bob_id, at(60 + 4 * DAY)).await;
    world.clock.advance_seconds(DAY);
    let data = world.stop().await;
    assert_eq!(date_in(data.path(), bob_id), at(60 + 4 * DAY));
}

/// Kicked or banned: gone at that moment.
#[tokio::test]
async fn a_kick_and_a_ban_are_dated() {
    let mut world = World::open().await;
    let kick = |user_id| ClientMessage::Kick { user_id };
    let ban = |user_id| ClientMessage::Ban {
        user_id,
        duration: BanDuration::Permanent,
    };
    let requests: [&dyn Fn(UserId) -> ClientMessage; 2] = [&kick, &ban];
    for (request, nickname) in requests.into_iter().zip(["bob", "carol"]) {
        let mut session = world.enter(&Client::new(), nickname, Status::Away).await;
        world.clock.advance_seconds(100);
        let now = Some(world.now());
        let request = request(session.user_id);
        world.admin.ask(request).await.0.unwrap();
        session
            .wait_for(|m| matches!(m, ServerMessage::Disconnected { .. }))
            .await;
        world.dated(session.user_id, now).await;
    }
    world.stop().await;
}

/// A whole visit in invisible leaves the date of before: connection, status,
/// profile, voice, lost connection in voice.
#[tokio::test]
async fn an_invisible_visit_leaves_no_trace() {
    let mut world = World::open().await;
    let client = Client::new();
    let bob = world.enter(&client, "bob", Status::Online).await;
    let bob_id = bob.user_id;
    world.clock.advance_seconds(100);
    world.close(bob).await;
    world.dated(bob_id, at(100)).await;

    world.clock.advance_seconds(DAY);
    let mut bob = world.enter(&client, "bob", Status::Invisible).await;
    world.clock.advance_seconds(DAY);
    set_status(&mut bob, Status::Invisible).await.0.unwrap();
    set_tagline(&mut bob, Some("Caché")).await.0.unwrap();
    bob.ask(join_voice(&bob, "salon")).await.0.unwrap();
    world.admin.wait_for(|m| is_voice_joined(m, bob_id)).await;
    world.clock.advance_seconds(DAY);
    bob.ask(ClientMessage::LeaveVoice).await.0.unwrap();
    world
        .admin
        .wait_for(|m| voice_left_of(m, bob_id).is_some())
        .await;
    world.clock.advance_seconds(DAY);
    bob.ask(join_voice(&bob, "salon")).await.0.unwrap();
    world.admin.wait_for(|m| is_voice_joined(m, bob_id)).await;
    world.clock.advance_seconds(DAY);
    // Seen in voice: their departure is announced, and still not noted.
    world.close(bob).await;
    let data = world.stop().await;
    assert_eq!(date_in(data.path(), bob_id), at(100));
}

/// Turning invisible is a departure, coming back an arrival, whatever comes
/// next; in voice too, where the others still see them.
#[tokio::test]
async fn both_ways_between_shown_and_invisible_are_dated() {
    let mut world = World::open().await;
    let mut bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let bob_id = bob.user_id;
    for (status, expected) in [
        (Status::Away, at(0)),
        (Status::Invisible, at(20)),
        (Status::Online, at(30)),
    ] {
        world.clock.advance_seconds(10);
        set_status(&mut bob, status).await.0.unwrap();
        world.dated(bob_id, expected).await;
    }
    bob.ask(join_voice(&bob, "salon")).await.0.unwrap();
    world.admin.wait_for(|m| is_voice_joined(m, bob_id)).await;
    world.clock.advance_seconds(10);
    set_status(&mut bob, Status::Invisible).await.0.unwrap();
    world.dated(bob_id, at(40)).await;
    world.clock.advance_seconds(10);
    world.close(bob).await;
    let data = world.stop().await;
    assert_eq!(date_in(data.path(), bob_id), at(40));
}

/// Fast passages: the last one is the one kept.
#[tokio::test]
async fn the_last_of_fast_passages_is_kept() {
    let world = World::open().await;
    let client = Client::new();
    let mut last = None;
    let mut bob_id = None;
    for _ in 0..10 {
        let mut bob = world.enter(&client, "bob", Status::Online).await;
        bob_id = Some(bob.user_id);
        world.clock.advance_seconds(1);
        set_status(&mut bob, Status::Invisible).await.0.unwrap();
        assert_eq!(fetch_status(&mut bob).await, Some(Status::Invisible));
        last = Some(world.now());
        world.clock.advance_seconds(1);
    }
    let data = world.stop().await;
    assert_eq!(date_in(data.path(), bob_id.unwrap()), last);
}

/// Someone who only ever came invisible is dated from their first arrival,
/// the one of the member count.
#[tokio::test]
async fn a_newcomer_in_invisible_has_their_arrival_date() {
    let world = World::open().await;
    let client = Client::new();
    world.clock.advance_seconds(5);
    let bob = world.enter(&client, "bob", Status::Invisible).await;
    let bob_id = bob.user_id;
    world.clock.advance_seconds(DAY);
    world.close_hidden(bob).await;
    let _again = world.enter(&client, "bob", Status::Invisible).await;
    world.clock.advance_seconds(DAY);
    let data = world.stop().await;
    assert_eq!(date_in(data.path(), bob_id), at(5));
}

/// A replacing session decides: shown by invisible is a departure, the other
/// way an arrival; the late end of the old one changes nothing.
#[tokio::test]
async fn a_replaced_session_is_dated_through_the_new_one() {
    let mut world = World::open().await;
    let client = Client::new();
    let mut old = world.enter(&client, "bob", Status::Online).await;
    let bob_id = old.user_id;
    for (status, expected) in [
        (Status::Invisible, at(10)),
        (Status::Invisible, at(10)),
        (Status::Online, at(30)),
        (Status::Away, at(40)),
    ] {
        world.clock.advance_seconds(10);
        let new = world.enter(&client, "bob", status).await;
        let reason = DisconnectReason::SessionReplaced;
        old.wait_for(|m| *m == ServerMessage::Disconnected { reason })
            .await;
        old = new;
        world.dated(bob_id, expected).await;
    }
    world.clock.advance_seconds(10);
    world.close(old).await;
    let data = world.stop().await;
    assert_eq!(date_in(data.path(), bob_id), at(50));
}

/// A connection refused, server full or member banned, is not noted.
#[tokio::test]
async fn a_refused_connection_is_not_dated() {
    let admin_client = Client::new();
    let text = format!(
        "name = \"Plein\"\nmax_users = 2\nadmins = [\"{}\"]\n\
         {WITH_VOICE}\n[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\n\
         audio_port = 0\n{OPEN_DEFAULTS}",
        admin_client.identity.public_key().to_hex()
    );
    let config = Config::from_toml(&text).unwrap();
    let mut world = World::open_with(config, admin_client, tempfile::tempdir().unwrap()).await;
    let address = world.server.local_addr();
    let client = Client::new();
    let bob = world.enter(&client, "bob", Status::Online).await;
    let bob_id = bob.user_id;
    world.clock.advance_seconds(10);
    world.close(bob).await;
    world.dated(bob_id, at(10)).await;

    let carol = world.enter(&Client::new(), "carol", Status::Online).await;
    world.clock.advance_seconds(10);
    let full = refused_login(address, &client, "bob").await;
    assert_eq!(full, ErrorCode::ServerFull);
    world.close(carol).await;
    let ban = ClientMessage::Ban {
        user_id: bob_id,
        duration: BanDuration::Permanent,
    };
    world.admin.ask(ban).await.0.unwrap();
    world.clock.advance_seconds(10);
    let banned = refused_login(address, &client, "bob").await;
    assert!(matches!(banned, ErrorCode::Banned { .. }));
    let data = world.stop().await;
    assert_eq!(date_in(data.path(), bob_id), at(10));
}

/// A member of before the update has no date until they come back shown: an
/// invisible visit does not give one.
#[tokio::test]
async fn a_member_without_a_date_gets_one_once_shown() {
    let world = World::open().await;
    let client = Client::new();
    let bob = world.enter(&client, "bob", Status::Online).await;
    let bob_id = bob.user_id;
    let admin_client = world.admin_client.twin();
    let data = world.stop().await;
    let forget = "UPDATE users SET last_seen_at = NULL";
    let file = rusqlite::Connection::open(data.path().join("disvoice.sqlite")).unwrap();
    file.execute(forget, []).unwrap();
    drop(file);

    let config = config_with_admin(&admin_client, WITH_VOICE);
    let mut world = World::open_with(config, admin_client, data).await;
    let bob = world.enter(&client, "bob", Status::Invisible).await;
    world.clock.advance_seconds(10);
    world.close_hidden(bob).await;
    assert_eq!(date_in(world.data.path(), bob_id), None);
    let bob = world.enter(&client, "bob", Status::Away).await;
    world
        .admin
        .wait_for(|m| is_connected(m, bob_id, Status::Away))
        .await;
    world.dated(bob_id, at(10)).await;
    drop(bob);
    world.stop().await;
}
