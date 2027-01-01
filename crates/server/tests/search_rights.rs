//! Search rights against a real server (F223, F54, F74, F110):
//! reserved channel for a member and for the guest of its voice, floor in
//! "since arrival" (and quoted message under the floor), member
//! demoted between two pages.

mod common;
mod policy_common;
mod reaction_common;
mod search_common;
mod support;
mod voice_common;

use common::settings::{Whom, allow};
use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelAction, ClientMessage, ErrorCode, HistoryState, Reply, SEARCH_PAGE_SIZE, ServerMessage,
};
use policy_common::{channel_named, post};
use reaction_common::CHANNELS;
use search_common::{SERVER, bodies, channel, first_page, ids, search};
use voice_common::{Member, start_with_admin};

/// F74, F223: a member finds nothing of a reserved channel, and targeting it
/// answers `not_found`, like an unknown channel; the admin finds everything there.
#[tokio::test]
async fn a_reserved_channel_is_hidden_from_members() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let (full, secret) = (
        channel_named(&chief, "complet"),
        channel_named(&chief, "secret"),
    );
    post(&mut chief, full, "plan public").await;
    post(&mut chief, secret, "plan secret").await;
    let (messages, _) = first_page(&mut alice, SERVER, "plan").await;
    assert_eq!(bodies(&messages), ["plan public"]);
    let refused = search(&mut alice, channel(secret), "plan", None).await;
    assert_eq!(refused, Err(ErrorCode::NotFound));
    let (messages, _) = first_page(&mut chief, SERVER, "plan").await;
    assert_eq!(bodies(&messages), ["plan secret", "plan public"]);
    let (messages, _) = first_page(&mut chief, channel(secret), "plan").await;
    assert_eq!(bodies(&messages), ["plan secret"]);
    server.shutdown().await;
}

/// F110, F223: the guest of the voice of a reserved channel receives `forbidden`
/// if they search its chat, and "whole server" does not scan it.
#[tokio::test]
async fn a_guest_does_not_search_the_reserved_chat() {
    let admin_client = Client::new();
    let server = start_with_admin(&admin_client).await;
    let (lobby, reserved) = (server.lobby, server.other);
    let mut chief = Member::connect_as(&server, admin_client.twin(), "chef").await;
    chief
        .connection
        .set_channel_setting(reserved, allow(ChannelAction::View, Whom::Admins))
        .await
        .unwrap();
    let mut alice = Member::connect(&server, "alice").await;
    post(&mut chief.connection, reserved, "consigne réservée").await;
    post(&mut chief.connection, server.text, "consigne publique").await;
    alice.request(voice_common::join(lobby)).await.unwrap();
    let order = ClientMessage::MoveVoice {
        user_id: alice.user_id,
        channel_id: reserved,
    };
    chief.request(order).await.unwrap();
    alice
        .expect(|message| matches!(message, ServerMessage::ViewRefreshed { .. }))
        .await;
    let refused = search(&mut alice.connection, channel(reserved), "consigne", None).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    let (messages, _) = first_page(&mut alice.connection, SERVER, "consigne").await;
    assert_eq!(bodies(&messages), ["consigne publique"]);
}

/// F54, F223: under the floor, a "since arrival" message is not
/// returned; in a channel with full history, it is.
#[tokio::test]
async fn the_floor_hides_old_messages_of_since_join_channels() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let (general, full) = (
        channel_named(&alice, "général"),
        channel_named(&alice, "complet"),
    );
    post(&mut alice, general, "ancien depuis l'arrivée").await;
    let old_full = post(&mut alice, full, "ancien complet").await.id;
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let fresh = post(&mut alice, general, "ancien puis neuf").await.id;
    let (messages, _) = first_page(&mut bob, SERVER, "ancien").await;
    assert_eq!(ids(&messages), [fresh, old_full]);
    let (messages, state) = first_page(&mut bob, channel(general), "ancien").await;
    assert_eq!(
        (ids(&messages), state),
        (vec![fresh], HistoryState::Complete)
    );
    let (messages, _) = first_page(&mut alice, channel(general), "ancien").await;
    assert_eq!(messages.len(), 2, "alice arrived before");
    server.shutdown().await;
}

/// F55, F213: a result above the floor that quotes a message under
/// the floor returns the quotation `unavailable` to this reader, `available` to
/// the one who reads the whole channel.
#[tokio::test]
async fn the_quoted_message_follows_the_reader_floor() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let general = channel_named(&alice, "général");
    let question = post(&mut alice, general, "question ancienne").await.id;
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let request = ClientMessage::SendMessage {
        channel_id: general,
        content: disvoice_protocol::OutgoingContent::text(policy_common::body("réponse claire")),
        reply_to: Some(question),
    };
    let (answer, _) = policy_common::ask(&mut alice, request).await;
    answer.unwrap();
    let (for_bob, _) = first_page(&mut bob, SERVER, "reponse").await;
    assert_eq!(bodies(&for_bob), ["réponse claire"]);
    assert_eq!(for_bob[0].reply, Some(Reply::Unavailable));
    let (for_alice, _) = first_page(&mut alice, SERVER, "reponse").await;
    assert!(matches!(
        &for_alice[0].reply,
        Some(Reply::Available { message_id, .. }) if *message_id == question
    ));
    server.shutdown().await;
}

/// F223: the rights are re-read at each page. An admin demoted between
/// two pages no longer receives anything from the reserved channel.
#[tokio::test]
async fn a_member_demoted_between_two_pages() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let (full, secret) = (
        channel_named(&chief, "complet"),
        channel_named(&chief, "secret"),
    );
    let mut public = Vec::new();
    for n in 0..20 {
        public.push(post(&mut chief, full, &format!("rapport {n}")).await.id);
    }
    // Promoted before: what precedes the access is not readable (F608).
    let alice_id = alice.welcome().user_id;
    chief.set_role(alice_id, Role::Admin).await.unwrap();
    for n in 0..20 {
        post(&mut chief, secret, &format!("rapport secret {n}")).await;
    }
    let (first, state) = first_page(&mut alice, SERVER, "rapport").await;
    assert_eq!((first.len(), state), (SEARCH_PAGE_SIZE, HistoryState::More));
    assert_eq!(first.iter().filter(|m| m.channel_id == secret).count(), 20);
    chief.set_role(alice_id, Role::Member).await.unwrap();
    let before = first.last().map(|message| message.id);
    let (second, state) = search(&mut alice, SERVER, "rapport", before).await.unwrap();
    assert_eq!(state, HistoryState::Complete);
    let expected: Vec<_> = public[..15].iter().rev().copied().collect();
    assert_eq!(ids(&second), expected);
    let (again, _) = first_page(&mut alice, SERVER, "rapport").await;
    assert!(again.iter().all(|message| message.channel_id == full));
    assert_eq!(again.len(), 20);
    server.shutdown().await;
}
