//! A banned member in their conversations (T124, F332), against a real
//! server: the direct message turns read only for the other member, and
//! open again at the unban; the banned member receives nothing of it; a
//! kick changes nothing; a group managed by a banned member passes to the
//! oldest other participant, and stays with them at the unban; with only
//! banned members left, the oldest of them manages it until a participant
//! is unbanned.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use blocking_common::{GENERAL, ban, kick, unban};
use common::{Client, config_with_admin};
use direct_common::{direct_with, group_with, leave, listed, received, updates};
use disvoice_protocol::{
    ClientMessage, ConversationChange, ConversationState, ErrorCode, ServerMessage,
};
use files_common::{Session, file};
use raw_common::Received;
use storage_common::{history, start_server};

/// Everything `session` receives until its connection closes.
async fn until_closed(session: &mut Session) -> Vec<ServerMessage> {
    let mut seen = Vec::new();
    while let Received::Message(message) = session.raw.receive().await {
        seen.push(*message);
    }
    seen
}

/// F332: banned, the other member of a direct message sees it read only,
/// can still read and delete their own message, and sees it open again at
/// the unban; the banned member receives nothing of it.
#[tokio::test]
async fn a_ban_makes_the_direct_message_read_only_for_the_other() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob_client = Client::new();
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let mine = alice.send(place, Some("avant"), &[]).await.unwrap();
    received(&mut bob).await;
    ban(&mut root, bob.user_id).await;
    let seen = until_closed(&mut bob).await;
    assert!(updates(&seen).is_empty(), "{seen:?}");
    let changed = updates(&received(&mut alice).await);
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].change, ConversationChange::StateChanged);
    assert_eq!(changed[0].state, ConversationState::ReadOnly);
    let listed_state = listed(&mut alice, place).await.unwrap().parts().state;
    assert_eq!(listed_state, ConversationState::ReadOnly);
    let sent = alice.send(place, Some("tu es là ?"), &[]).await.map(|_| ());
    assert_eq!(sent, Err(ErrorCode::ConversationReadOnly));
    let begun = alice.begin(place, file("a.bin", 4)).await.map(|_| ());
    assert_eq!(begun, Err(ErrorCode::ConversationReadOnly));
    assert_eq!(history(&mut alice, place).await.len(), 1);
    let delete = ClientMessage::DeleteMessage {
        message_id: mine.id,
    };
    assert_eq!(alice.ask(delete).await.0, Ok(()));
    unban(&mut root, bob_client.identity.public_key()).await;
    let changed = updates(&received(&mut alice).await);
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].state, ConversationState::Open);
    assert!(alice.send(place, Some("rebonjour"), &[]).await.is_ok());
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let state = listed(&mut bob, place).await.unwrap().parts().state;
    assert_eq!(state, ConversationState::Open);
    server.shutdown().await;
}

/// F332: a kicked member leaves their conversations as they are.
#[tokio::test]
async fn a_kick_changes_nothing() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    alice.send(place, Some("avant"), &[]).await.unwrap();
    kick(&mut root, bob.user_id).await;
    until_closed(&mut bob).await;
    assert!(updates(&received(&mut alice).await).is_empty());
    assert!(alice.send(place, Some("après"), &[]).await.is_ok());
    server.shutdown().await;
}

/// F319, F332: a group managed by a banned member passes to the oldest
/// other participant, `manager_changed` to them; unbanned, the old manager
/// does not take it back.
#[tokio::test]
async fn a_banned_manager_is_replaced_for_good() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let alice_client = Client::new();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let group = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    ban(&mut root, alice.user_id).await;
    let successor = bob.user_id.min(carol.user_id);
    for other in [&mut bob, &mut carol] {
        let changed = updates(&received(other).await);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].change, ConversationChange::ManagerChanged);
        assert_eq!(changed[0].manager, Some(successor));
    }
    unban(&mut root, alice_client.identity.public_key()).await;
    assert!(updates(&received(&mut bob).await).is_empty());
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let manager = listed(&mut alice, group).await.unwrap().parts().manager;
    assert_eq!(manager, Some(successor));
    server.shutdown().await;
}

/// F319, F332: when only banned members remain, the oldest of them manages
/// the group, still banned; the other, unbanned, becomes manager.
#[tokio::test]
async fn with_only_banned_members_left_the_oldest_manages() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let carol_client = Client::new();
    let carol = Session::open(address, &carol_client, "carol").await;
    let (bob_id, carol_id) = (bob.user_id, carol.user_id);
    let group = group_with(&mut alice, &[bob_id, carol_id]).await;
    ban(&mut root, bob_id).await;
    ban(&mut root, carol_id).await;
    assert!(updates(&received(&mut alice).await).is_empty());
    assert_eq!(leave(&mut alice, group).await, Ok(()));
    unban(&mut root, carol_client.identity.public_key()).await;
    let mut carol = Session::open(address, &carol_client, "carol").await;
    let manager = listed(&mut carol, group).await.unwrap().parts().manager;
    assert_eq!(manager, Some(carol_id));
    drop((bob, root));
    server.shutdown().await;
}

/// F319, F332: a manager banned last, all the others banned already, keeps
/// the group; the first participant unbanned then becomes manager,
/// read again at its reconnection.
#[tokio::test]
async fn a_manager_banned_last_hands_over_at_the_first_unban() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob_client = Client::new();
    let bob = Session::open(address, &bob_client, "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let (alice_id, bob_id, carol_id) = (alice.user_id, bob.user_id, carol.user_id);
    let group = group_with(&mut alice, &[bob_id, carol_id]).await;
    ban(&mut root, bob_id).await;
    ban(&mut root, carol_id).await;
    assert!(updates(&received(&mut alice).await).is_empty());
    ban(&mut root, alice_id).await;
    let seen = until_closed(&mut alice).await;
    assert!(updates(&seen).is_empty(), "{seen:?}");
    unban(&mut root, bob_client.identity.public_key()).await;
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let manager = listed(&mut bob, group).await.unwrap().parts().manager;
    assert_eq!(manager, Some(bob_id));
    drop((carol, root));
    server.shutdown().await;
}
