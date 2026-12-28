//! Anchored history of protocol 5 (F214) against a real server: four
//! anchors and their two states, refusal of `around`, deleted bounds, nothing
//! revealed of a reserved channel nor from before the arrival, page bounded in
//! bytes, quoted text included. Search: `search.rs`.

mod common;
mod policy_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_client_core::{Connection, HistoryPage};
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, ErrorCode, History, HistoryAnchor, HistoryState,
    MAX_MESSAGE_CHARS, MAX_PAGE_BYTES, MessageId, PinState, ServerMessage,
};
use policy_common::{ask, channel_named, post};
use support::{rejection, wait_for};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
                        [[channels]]\nname = \"autre\"\ntype = \"text\"\n";

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

/// Identifiers of the page, from oldest to newest.
fn ascending(page: &HistoryPage) -> Vec<MessageId> {
    page.messages
        .iter()
        .rev()
        .map(|message| message.id)
        .collect()
}

async fn fetch(
    connection: &mut Connection,
    channel: ChannelId,
    anchor: HistoryAnchor,
) -> HistoryPage {
    connection.fetch_history_at(channel, anchor).await.unwrap()
}

/// Page received as the server sends it; its frame, the JSON of the
/// message, fits in `MAX_PAGE_BYTES`. Returns its messages, from newest
/// to oldest, and its two states.
async fn raw_page(
    connection: &mut Connection,
    channel_id: ChannelId,
    anchor: HistoryAnchor,
) -> (Vec<ChatMessage>, HistoryState, HistoryState) {
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    connection.send(request).await.unwrap();
    let page = wait_for(connection, |message| {
        matches!(message, ServerMessage::History(_))
    })
    .await;
    let bytes = serde_json::to_string(&page).unwrap().len();
    assert!(bytes <= MAX_PAGE_BYTES, "{bytes} bytes");
    let ServerMessage::History(History {
        messages,
        older,
        newer,
        reactions,
        ..
    }) = page
    else {
        unreachable!()
    };
    // Nothing of what will come later is served yet.
    assert!(reactions.is_empty());
    (messages, older, newer)
}

async fn posted(connection: &mut Connection, channel: ChannelId, count: usize) -> Vec<MessageId> {
    let mut ids = Vec::new();
    for index in 0..count {
        ids.push(post(connection, channel, &format!("m{index}")).await.id);
    }
    ids
}

/// `latest`, `before`, `after` and `around`, with their two states.
#[tokio::test]
async fn the_four_anchors_and_their_states() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let general = channel_named(&alice, "général");
    let sent = posted(&mut alice, general, 80).await;
    let latest = fetch(&mut alice, general, HistoryAnchor::Latest).await;
    assert_eq!(ascending(&latest), sent[30..]);
    assert_eq!((latest.older, latest.newer), (MORE, DONE));
    let message_id = sent[40];
    let before = fetch(&mut alice, general, HistoryAnchor::Before { message_id }).await;
    assert_eq!(ascending(&before), sent[..40]);
    assert_eq!((before.older, before.newer), (DONE, MORE));
    // `after` returns the messages that follow immediately.
    let message_id = sent[9];
    let after = fetch(&mut alice, general, HistoryAnchor::After { message_id }).await;
    assert_eq!(ascending(&after), sent[10..60]);
    assert_eq!((after.older, after.newer), (MORE, MORE));
    let message_id = sent[60];
    let tail = fetch(&mut alice, general, HistoryAnchor::After { message_id }).await;
    assert_eq!(ascending(&tail), sent[61..]);
    assert_eq!((tail.older, tail.newer), (MORE, DONE));
    let message_id = sent[40];
    let around = fetch(&mut alice, general, HistoryAnchor::Around { message_id }).await;
    assert_eq!(ascending(&around), sent[15..65]);
    assert_eq!((around.older, around.newer), (MORE, MORE));
    server.shutdown().await;
}

/// `around` requires a readable message of the channel; `before` and `after` on a
/// deleted message return the rest.
#[tokio::test]
async fn around_refuses_what_cannot_be_read_and_bounds_may_be_deleted() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let (general, other) = (
        channel_named(&alice, "général"),
        channel_named(&alice, "autre"),
    );
    let elsewhere = post(&mut alice, other, "ailleurs").await.id;
    let sent = posted(&mut alice, general, 5).await;
    alice.delete_message(sent[2]).await.unwrap();
    let mut bob = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let unknown = MessageId::new(9_999).unwrap();
    for message_id in [unknown, sent[2], elsewhere] {
        let page = alice
            .fetch_history_at(general, HistoryAnchor::Around { message_id })
            .await;
        assert_eq!(rejection(page), ErrorCode::NotFound, "{message_id}");
    }
    // "Since arrival": under bob's floor.
    let message_id = sent[0];
    let page = bob
        .fetch_history_at(general, HistoryAnchor::Around { message_id })
        .await;
    assert_eq!(rejection(page), ErrorCode::NotFound);
    let message_id = sent[2];
    let after = fetch(&mut alice, general, HistoryAnchor::After { message_id }).await;
    assert_eq!(ascending(&after), sent[3..]);
    let before = fetch(&mut alice, general, HistoryAnchor::Before { message_id }).await;
    assert_eq!(ascending(&before), sent[..2]);
    assert_eq!((before.older, before.newer), (DONE, MORE));
    server.shutdown().await;
}

/// 50 messages of 2,000 characters of 4 bytes: the frame stays under
/// `MAX_PAGE_BYTES` (48 KiB, hence under 64 KiB), and `around` keeps the
/// targeted message.
#[tokio::test]
async fn pages_stay_under_a_frame() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let general = channel_named(&alice, "général");
    let long = "😀".repeat(MAX_MESSAGE_CHARS);
    let mut sent = Vec::new();
    for _ in 0..50 {
        sent.push(post(&mut alice, general, &long).await.id);
    }
    let (messages, older, newer) = raw_page(&mut alice, general, HistoryAnchor::Latest).await;
    assert!(!messages.is_empty() && messages.len() < 50);
    assert_eq!((older, newer), (MORE, DONE));
    assert!(messages.iter().all(|message| message.reply.is_none()));
    assert!(
        messages
            .iter()
            .all(|message| message.pin == PinState::Unpinned)
    );
    let message_id = sent[25];
    let anchor = HistoryAnchor::Around { message_id };
    let (around, older, newer) = raw_page(&mut alice, general, anchor).await;
    assert!(around.iter().any(|message| message.id == message_id));
    assert_eq!((older, newer), (MORE, MORE));
    server.shutdown().await;
}

/// Replies of 2,000 characters of 4 bytes quoting an equally long message:
/// the quoted text counts in the page budget, which keeps fewer
/// messages than a page without quotation and stays under `MAX_PAGE_BYTES`.
#[tokio::test]
async fn quoted_text_counts_in_the_page_size() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let general = channel_named(&alice, "général");
    let long = "😀".repeat(MAX_MESSAGE_CHARS);
    let target = post(&mut alice, general, &long).await.id;
    for _ in 0..50 {
        let request = ClientMessage::SendMessage {
            channel_id: general,
            content: disvoice_protocol::OutgoingContent::text(policy_common::body(&long)),
            reply_to: Some(target),
        };
        assert_eq!(ask(&mut alice, request).await.0, Ok(()));
    }
    let (messages, older, _) = raw_page(&mut alice, general, HistoryAnchor::Latest).await;
    assert_eq!(older, MORE);
    assert!(!messages.is_empty());
    assert!(messages.iter().all(|message| message.reply.is_some()));
    // Without the quoted text, twice as many messages would fit: the page
    // keeps at most half, plus one.
    let alone = MAX_PAGE_BYTES / (long.len() + 100);
    assert!(
        messages.len() <= alone / 2 + 1,
        "{} messages",
        messages.len()
    );
    server.shutdown().await;
}

/// `around` by a member on a message of a reserved channel: same answer
/// as for a nonexistent message, whether they ask through the reserved channel
/// or through a public channel.
#[tokio::test]
async fn around_does_not_reveal_a_reserved_message() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let channels = format!(
        "{CHANNELS}[[channels]]\nname = \"secret\"\ntype = \"text\"\naudience = \"admins\"\n"
    );
    let server = start_server(config_with_admin(&admin, &channels), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let (general, reserved) = (
        channel_named(&chief, "général"),
        channel_named(&chief, "secret"),
    );
    let secret = post(&mut chief, reserved, "secret").await.id;
    let mut bob = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let mut around = async |channel, message_id| {
        let anchor = HistoryAnchor::Around { message_id };
        rejection(bob.fetch_history_at(channel, anchor).await)
    };
    let unknown = around(general, MessageId::new(9_999).unwrap()).await;
    assert_eq!(unknown, ErrorCode::NotFound);
    assert_eq!(around(general, secret).await, unknown);
    assert_eq!(around(reserved, secret).await, unknown);
    server.shutdown().await;
}

/// Under the floor of a "since arrival" channel, `before` and `after`
/// return the same page, `older` and `newer` included, whether the bound exists
/// or not.
#[tokio::test]
async fn bounds_under_the_floor_reveal_nothing() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let general = channel_named(&alice, "général");
    let old = posted(&mut alice, general, 4).await;
    alice.delete_message(old[2]).await.unwrap();
    let mut bob = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let recent = posted(&mut alice, general, 3).await;
    let (existing, gone) = (old[1], old[2]);
    let mut seen = async |anchor| {
        let page = fetch(&mut bob, general, anchor).await;
        (ascending(&page), page.older, page.newer)
    };
    let before = |message_id| HistoryAnchor::Before { message_id };
    let after = |message_id| HistoryAnchor::After { message_id };
    let from_existing = seen(before(existing)).await;
    assert_eq!(from_existing, (Vec::new(), DONE, MORE));
    assert_eq!(seen(before(gone)).await, from_existing);
    let from_existing = seen(after(existing)).await;
    assert_eq!(from_existing, (recent, DONE, DONE));
    assert_eq!(seen(after(gone)).await, from_existing);
    server.shutdown().await;
}
