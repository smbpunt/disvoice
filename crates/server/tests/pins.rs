//! Pinned messages against a real server (F217 to F219): 50th accepted,
//! 51st refused; pinning twice; unpinning; deleted pinned message;
//! member refused; broadcasts and list filtered by the floor, list
//! paginated and bounded in bytes. The guest: `reaction_rights.rs`.

mod common;
mod policy_common;
mod reaction_common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Connection;
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, ErrorCode, HistoryState, MAX_PAGE_BYTES,
    MAX_PINS_PER_CHANNEL, MessageBody, MessageId, PinState, ServerMessage,
};
use policy_common::{ask, channel_named, collect_until, created_text, post};
use reaction_common::{CHANNELS, latest_page};
use support::wait_for;

fn pin(message_id: MessageId) -> ClientMessage {
    ClientMessage::PinMessage { message_id }
}

fn unpin(message_id: MessageId) -> ClientMessage {
    ClientMessage::UnpinMessage { message_id }
}

/// Page of pinned messages as the server sends it; its frame fits in
/// `MAX_PAGE_BYTES`.
async fn pins_page(
    connection: &mut Connection,
    channel_id: ChannelId,
    before: Option<MessageId>,
) -> (Vec<ChatMessage>, HistoryState) {
    let request = ClientMessage::FetchPins { channel_id, before };
    connection.send(request).await.unwrap();
    let page = wait_for(connection, |message| {
        matches!(message, ServerMessage::Pins { channel_id: id, .. } if *id == channel_id)
    })
    .await;
    let bytes = serde_json::to_vec(&page).unwrap().len();
    assert!(bytes <= MAX_PAGE_BYTES, "{bytes} bytes");
    match page {
        ServerMessage::Pins {
            messages, state, ..
        } => (messages, state),
        other => unreachable!("{other:?}"),
    }
}

fn ids(messages: &[ChatMessage]) -> Vec<MessageId> {
    messages.iter().map(|message| message.id).collect()
}

/// F217: the 50th pinned message passes, the 51st is refused; pinning twice is
/// without effect; unpinning gives the place back; a member is refused.
#[tokio::test]
async fn fifty_pins_per_channel_for_admins_only() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let general = channel_named(&chief, "général");
    let mut sent = Vec::new();
    for n in 0..=MAX_PINS_PER_CHANNEL {
        sent.push(post(&mut alice, general, &format!("m{n}")).await.id);
    }
    assert_eq!(
        ask(&mut alice, pin(sent[0])).await.0,
        Err(ErrorCode::Forbidden)
    );
    for id in &sent[..MAX_PINS_PER_CHANNEL] {
        assert_eq!(ask(&mut chief, pin(*id)).await.0, Ok(()), "{id}");
    }
    let last = sent[MAX_PINS_PER_CHANNEL];
    assert_eq!(
        ask(&mut chief, pin(last)).await.0,
        Err(ErrorCode::PinLimitReached)
    );
    // Already pinned: accepted without effect, even at 50.
    assert_eq!(ask(&mut chief, pin(sent[0])).await.0, Ok(()));
    assert_eq!(ask(&mut chief, unpin(sent[0])).await.0, Ok(()));
    let unpinned = ServerMessage::MessageUnpinned {
        channel_id: general,
        message_id: sent[0],
    };
    let received = collect_until(&mut alice, |message| *message == unpinned).await;
    let pinned = |message: &&ServerMessage| matches!(message, ServerMessage::MessagePinned { .. });
    assert_eq!(received.iter().filter(pinned).count(), MAX_PINS_PER_CHANNEL);
    assert_eq!(
        ask(&mut alice, unpin(last)).await.0,
        Err(ErrorCode::Forbidden)
    );
    // Not pinned: accepted without effect; the place came back.
    assert_eq!(ask(&mut chief, unpin(sent[0])).await.0, Ok(()));
    assert_eq!(ask(&mut chief, pin(last)).await.0, Ok(()));
    // The 50 most recent, `sent[1..]`, are all pinned.
    let (messages, _) = latest_page(&mut alice, general).await;
    let pins: Vec<_> = messages.iter().map(|message| message.pin).collect();
    assert_eq!(pins, [PinState::Pinned; MAX_PINS_PER_CHANNEL]);
    let (listed, _) = pins_page(&mut alice, general, None).await;
    assert_eq!(listed.last().map(|message| message.id), Some(sent[1]));
    server.shutdown().await;
}

/// F219: an edited pinned message stays so in `message_edited`;
/// deleted, it leaves the list: readers receive `message_deleted`,
/// without `message_unpinned`.
#[tokio::test]
async fn a_deleted_pin_leaves_the_list() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let general = channel_named(&chief, "général");
    let kept = post(&mut alice, general, "gardé").await.id;
    let gone = post(&mut alice, general, "supprimé").await.id;
    for id in [kept, gone] {
        assert_eq!(ask(&mut chief, pin(id)).await.0, Ok(()));
    }
    assert_eq!(
        ids(&pins_page(&mut alice, general, None).await.0),
        [gone, kept]
    );
    let body = MessageBody::new("gardé, corrigé").unwrap();
    alice.edit_message(kept, body).await.unwrap();
    let edited = collect_until(
        &mut chief,
        |message| matches!(message, ServerMessage::MessageEdited { message } if message.id == kept),
    )
    .await;
    match edited.last() {
        Some(ServerMessage::MessageEdited { message }) => assert_eq!(message.pin, PinState::Pinned),
        other => unreachable!("{other:?}"),
    }
    alice.delete_message(gone).await.unwrap();
    post(&mut alice, general, "témoin").await;
    let received = collect_until(&mut chief, created_text("témoin")).await;
    let deleted = |message: &&ServerMessage| matches!(message, ServerMessage::MessageDeleted { message_id, .. } if *message_id == gone);
    assert_eq!(received.iter().filter(deleted).count(), 1, "{received:?}");
    let unpinned =
        |message: &ServerMessage| matches!(message, ServerMessage::MessageUnpinned { .. });
    assert!(!received.iter().any(unpinned), "{received:?}");
    let (messages, state) = pins_page(&mut alice, general, None).await;
    assert_eq!(
        (ids(&messages), state),
        (vec![kept], HistoryState::Complete)
    );
    assert_eq!(messages[0].pin, PinState::Pinned);
    let (history, _) = latest_page(&mut alice, general).await;
    let pins: Vec<_> = history
        .iter()
        .map(|message| (message.id, message.pin))
        .collect();
    let witness = history[0].id;
    assert_eq!(
        pins,
        [(witness, PinState::Unpinned), (kept, PinState::Pinned)]
    );
    server.shutdown().await;
}

/// F55, F218: pin and list reach only those who read the
/// message: the member who arrived afterwards receives neither `message_pinned` nor
/// `message_unpinned` and does not see the pinned message; a reserved channel is
/// not found for a member.
#[tokio::test]
async fn pins_follow_the_floor_and_the_reserved_channel() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let (general, secret) = (
        channel_named(&chief, "général"),
        channel_named(&chief, "secret"),
    );
    let old = post(&mut chief, general, "avant carol").await.id;
    let hidden = post(&mut chief, secret, "réservé").await.id;
    let mut carol = Client::new().connect(address, "carol", None).await.unwrap();
    let fresh = post(&mut chief, general, "après carol").await.id;
    for id in [old, hidden, fresh] {
        assert_eq!(ask(&mut chief, pin(id)).await.0, Ok(()));
    }
    post(&mut chief, general, "témoin").await;
    let received = collect_until(&mut carol, created_text("témoin")).await;
    let pinned: Vec<MessageId> = received
        .iter()
        .filter_map(|message| match message {
            ServerMessage::MessagePinned { message_id, .. } => Some(*message_id),
            _ => None,
        })
        .collect();
    assert_eq!(pinned, [fresh]);
    assert_eq!(ids(&pins_page(&mut carol, general, None).await.0), [fresh]);
    assert_eq!(
        ids(&pins_page(&mut chief, general, None).await.0),
        [fresh, old]
    );
    let hidden_list = ClientMessage::FetchPins {
        channel_id: secret,
        before: None,
    };
    assert_eq!(
        ask(&mut carol, hidden_list).await.0,
        Err(ErrorCode::NotFound)
    );
    assert_eq!(ask(&mut carol, pin(old)).await.0, Err(ErrorCode::NotFound));
    // Unpinning follows the same filter: only `fresh` reaches carol, before
    // the witness message.
    for id in [old, hidden, fresh] {
        assert_eq!(ask(&mut chief, unpin(id)).await.0, Ok(()));
    }
    post(&mut chief, general, "témoin désépinglé").await;
    let received = collect_until(&mut carol, created_text("témoin désépinglé")).await;
    let unpinned: Vec<MessageId> = received
        .iter()
        .filter_map(|message| match message {
            ServerMessage::MessageUnpinned { message_id, .. } => Some(*message_id),
            _ => None,
        })
        .collect();
    assert_eq!(unpinned, [fresh]);
    server.shutdown().await;
}

/// F218: 50 long pinned messages do not fit in a frame: each page
/// keeps the most recent (`more`), the rest starts from the oldest received, and
/// the pages end to end return all the pinned messages, from newest to
/// oldest.
#[tokio::test]
async fn the_list_is_paged_in_bytes() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let general = channel_named(&chief, "général");
    let text = "é".repeat(1_500);
    let mut sent = Vec::new();
    for _ in 0..MAX_PINS_PER_CHANNEL {
        let id = post(&mut chief, general, &text).await.id;
        assert_eq!(ask(&mut chief, pin(id)).await.0, Ok(()));
        sent.push(id);
    }
    let (first, mut state) = pins_page(&mut chief, general, None).await;
    assert_eq!(state, HistoryState::More);
    assert!(first.len() < MAX_PINS_PER_CHANNEL, "{}", first.len());
    let mut all = ids(&first);
    while state == HistoryState::More {
        let oldest = all.last().copied();
        let (page, next) = pins_page(&mut chief, general, oldest).await;
        assert!(!page.is_empty());
        all.extend(ids(&page));
        state = next;
    }
    sent.reverse();
    assert_eq!(all, sent);
    server.shutdown().await;
}
