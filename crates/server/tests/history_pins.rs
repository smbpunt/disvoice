//! Pinned messages named by each history page, against a real server (F218):
//! what gives the client its button, without a request of its own; a message
//! that the reader cannot read is neither named nor counted (F55).

mod common;
mod policy_common;
mod reaction_common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ClientMessage, HISTORY_PAGE_SIZE, History, HistoryAnchor, MessageId, ServerMessage,
};
use policy_common::{ask, channel_named, post};
use reaction_common::CHANNELS;
use support::wait_for;

async fn pin(admin: &mut Connection, message_id: MessageId) {
    let request = ClientMessage::PinMessage { message_id };
    assert_eq!(ask(admin, request).await.0, Ok(()));
}

/// Messages of the latest page and pinned messages that it names.
async fn latest(
    connection: &mut Connection,
    channel_id: ChannelId,
) -> (Vec<MessageId>, Vec<MessageId>) {
    let anchor = HistoryAnchor::Latest;
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    connection.send(request).await.unwrap();
    let page = wait_for(
        connection,
        |message| matches!(message, ServerMessage::History(page) if page.channel_id == channel_id),
    )
    .await;
    let ServerMessage::History(History { messages, pins, .. }) = page else {
        unreachable!()
    };
    let ids = messages.into_iter().map(|message| message.id).collect();
    (ids, pins.as_slice().to_vec())
}

/// F218: the latest page names a pinned message older than all of its own;
/// deleted, it is no longer named.
#[tokio::test]
async fn a_page_names_a_pinned_message_that_it_does_not_hold() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let general = channel_named(&chief, "général");
    let old = post(&mut alice, general, "ancien").await.id;
    for n in 0..HISTORY_PAGE_SIZE {
        post(&mut alice, general, &format!("m{n}")).await;
    }
    assert!(latest(&mut alice, general).await.1.is_empty());
    pin(&mut chief, old).await;
    let (messages, pins) = latest(&mut alice, general).await;
    assert!(!messages.contains(&old));
    assert_eq!(pins, [old]);
    alice.delete_message(old).await.unwrap();
    assert!(latest(&mut alice, general).await.1.is_empty());
    server.shutdown().await;
}

/// F55, F218: whoever arrived after a pinned message is told nothing of it,
/// in "since arrival"; the full history names it.
#[tokio::test]
async fn an_unreadable_pinned_message_is_not_counted() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let general = channel_named(&chief, "général");
    let full = channel_named(&chief, "complet");
    let old = post(&mut chief, general, "avant carol").await.id;
    let shared = post(&mut chief, full, "avant carol").await.id;
    let mut carol = Client::new().connect(address, "carol", None).await.unwrap();
    for id in [old, shared] {
        pin(&mut chief, id).await;
    }
    assert_eq!(latest(&mut chief, general).await.1, [old]);
    assert!(latest(&mut carol, general).await.1.is_empty());
    assert_eq!(latest(&mut carol, full).await.1, [shared]);
    let fresh = post(&mut chief, general, "après carol").await.id;
    pin(&mut chief, fresh).await;
    assert_eq!(latest(&mut carol, general).await.1, [fresh]);
    server.shutdown().await;
}
