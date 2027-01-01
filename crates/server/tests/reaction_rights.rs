//! Reactions against a real server, rights and readers side (F206, F207,
//! F55, F74, F110): history badges and their order, unreadable
//! message (`not_found`, guest included), broadcasts filtered by
//! the floor and the reserved channel, reaction that is neither an unread nor a
//! modification.

mod common;
mod policy_common;
mod reaction_common;
mod support;
mod voice_common;

use common::settings::{Whom, allow};
use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{ChannelAction, ClientMessage, ErrorCode, OwnReaction, ServerMessage};
use policy_common::{ask, channel_named, collect_until, post};
use reaction_common::{CHANNELS, badges, emoji, latest_page, react, unreact};
use voice_common::{Member, start_with_admin};

const REACTED: OwnReaction = OwnReaction::Reacted;
const NONE: OwnReaction = OwnReaction::None;

fn seen(text: &str, count: u32, own: OwnReaction) -> (String, u32, OwnReaction) {
    (text.to_owned(), count, own)
}

/// F206: the history carries the badges of each message, ordered by
/// the oldest reaction still present, with "I reacted" specific
/// to the requester; a reaction does not modify the message.
#[tokio::test]
async fn history_carries_ordered_reactions_for_each_reader() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let general = channel_named(&alice, "général");
    let first = post(&mut alice, general, "un").await.id;
    let second = post(&mut alice, general, "deux").await.id;
    assert_eq!(ask(&mut bob, react(first, "🎉")).await.0, Ok(()));
    assert_eq!(ask(&mut alice, react(first, "👍")).await.0, Ok(()));
    assert_eq!(ask(&mut alice, react(first, "🎉")).await.0, Ok(()));
    assert_eq!(ask(&mut bob, react(second, "🔥")).await.0, Ok(()));
    let (messages, reactions) = latest_page(&mut alice, general).await;
    assert!(messages.iter().all(|message| message.edited_at.is_none()));
    // Badges in the order of the messages, from newest to oldest.
    let order: Vec<_> = reactions
        .iter()
        .map(|reaction| reaction.message_id)
        .collect();
    assert_eq!(order, [second, first, first]);
    assert_eq!(badges(&reactions, second), [seen("🔥", 1, NONE)]);
    assert_eq!(
        badges(&reactions, first),
        [seen("🎉", 2, REACTED), seen("👍", 1, REACTED)]
    );
    // Bob, the first under 🎉, removes his: 👍 becomes the oldest.
    assert_eq!(ask(&mut bob, unreact(first, "🎉")).await.0, Ok(()));
    let (_, reactions) = latest_page(&mut bob, general).await;
    assert_eq!(
        badges(&reactions, first),
        [seen("👍", 1, NONE), seen("🎉", 1, NONE)]
    );
    assert_eq!(badges(&reactions, second), [seen("🔥", 1, REACTED)]);
    server.shutdown().await;
}

/// F55, F74: unknown message, from a reserved channel for a member, or
/// predating the arrival in "since arrival": `not_found` for all
/// reaction requests, as for a message that does not exist.
#[tokio::test]
async fn unreadable_messages_are_not_found() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let (general, secret) = (
        channel_named(&chief, "général"),
        channel_named(&chief, "secret"),
    );
    let hidden = post(&mut chief, secret, "réservé").await.id;
    let old = post(&mut chief, general, "avant carol").await.id;
    let mut carol = Client::new().connect(address, "carol", None).await.unwrap();
    let unknown = disvoice_protocol::MessageId::new(9_999).unwrap();
    let thumbs = emoji("👍");
    for message_id in [hidden, old, unknown] {
        for request in [
            react(message_id, "👍"),
            unreact(message_id, "👍"),
            ClientMessage::FetchReactors {
                message_id,
                emoji: thumbs,
            },
        ] {
            let (answer, received) = ask(&mut carol, request).await;
            assert_eq!(answer, Err(ErrorCode::NotFound), "{message_id}");
            let leaked = |message: &ServerMessage| {
                matches!(
                    message,
                    ServerMessage::Reactors { .. } | ServerMessage::ReactionChanged { .. }
                )
            };
            assert!(!received.iter().any(leaked), "{received:?}");
        }
    }
    let clear = ClientMessage::ClearReaction {
        message_id: unknown,
        emoji: thumbs,
    };
    assert_eq!(ask(&mut chief, clear).await.0, Err(ErrorCode::NotFound));
    // The admin, who arrived before, reacts to the message that carol does not read.
    assert_eq!(ask(&mut chief, react(old, "👍")).await.0, Ok(()));
    server.shutdown().await;
}

/// F110: a member invited to the voice of a reserved channel receives
/// `not_found` for a message of their chat as for an unknown
/// identifier, `forbidden` for the list of pinned messages of the channel, and receives
/// neither its reactions nor its pins.
#[tokio::test]
async fn a_guest_does_not_react_in_the_reserved_chat() {
    let admin_client = Client::new();
    let server = start_with_admin(&admin_client).await;
    let (lobby, reserved) = (server.lobby, server.other);
    let mut chief = Member::connect_as(&server, admin_client.twin(), "chef").await;
    chief
        .connection
        .set_channel_setting(reserved, allow(ChannelAction::View, Whom::Admins))
        .await
        .unwrap();
    let target = post(&mut chief.connection, reserved, "réservé").await.id;
    let mut alice = Member::connect(&server, "alice").await;
    alice.request(voice_common::join(lobby)).await.unwrap();
    let order = ClientMessage::MoveVoice {
        user_id: alice.user_id,
        channel_id: reserved,
    };
    chief.request(order).await.unwrap();
    alice
        .expect(|message| matches!(message, ServerMessage::ViewRefreshed { .. }))
        .await;
    let unknown = disvoice_protocol::MessageId::new(9_999).unwrap();
    let existing = by_message_id(&mut alice, target).await;
    assert_eq!(existing, vec![Err(ErrorCode::NotFound); 6]);
    assert_eq!(existing, by_message_id(&mut alice, unknown).await);
    let list = ClientMessage::FetchPins {
        channel_id: reserved,
        before: None,
    };
    assert_eq!(alice.request(list).await, Err(ErrorCode::Forbidden));
    // Neither reaction, nor removal for everyone, nor pin, nor unpin.
    chief.request(react(target, "👍")).await.unwrap();
    chief.request(pin(target)).await.unwrap();
    chief.request(clear(target, "👍")).await.unwrap();
    chief
        .request(ClientMessage::UnpinMessage { message_id: target })
        .await
        .unwrap();
    post(&mut chief.connection, server.text, "témoin").await;
    let received =
        collect_until(&mut alice.connection, policy_common::created_text("témoin")).await;
    let leaked = |message: &ServerMessage| {
        matches!(
            message,
            ServerMessage::ReactionChanged { .. }
                | ServerMessage::ReactionCleared { .. }
                | ServerMessage::MessagePinned { .. }
                | ServerMessage::MessageUnpinned { .. }
        )
    };
    assert!(!received.iter().any(leaked), "{received:?}");
}

fn pin(message_id: disvoice_protocol::MessageId) -> ClientMessage {
    ClientMessage::PinMessage { message_id }
}

fn clear(message_id: disvoice_protocol::MessageId, text: &str) -> ClientMessage {
    ClientMessage::ClearReaction {
        message_id,
        emoji: emoji(text),
    }
}

/// Responses of the guest to the six requests addressed by `message_id`.
async fn by_message_id(
    guest: &mut Member,
    message_id: disvoice_protocol::MessageId,
) -> Vec<Result<(), ErrorCode>> {
    let requests = [
        react(message_id, "👍"),
        unreact(message_id, "👍"),
        clear(message_id, "👍"),
        ClientMessage::FetchReactors {
            message_id,
            emoji: emoji("👍"),
        },
        pin(message_id),
        ClientMessage::UnpinMessage { message_id },
    ];
    let mut answers = Vec::new();
    for request in requests {
        answers.push(guest.request(request).await);
    }
    answers
}

/// F55, F74, F207, F210: a reaction, or its removal for everyone, reaches
/// only those who can read the message: neither the member who arrived after it, nor
/// a member for a reserved channel; the reader who arrived afterwards receives it for
/// a recent message.
#[tokio::test]
async fn reactions_reach_only_readers_of_the_message() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let (general, secret) = (
        channel_named(&chief, "général"),
        channel_named(&chief, "secret"),
    );
    let hidden = post(&mut chief, secret, "réservé").await;
    let old = post(&mut chief, general, "avant carol").await;
    let mut carol = Client::new().connect(address, "carol", None).await.unwrap();
    let chief_id = chief.welcome().user_id;
    assert_eq!(ask(&mut chief, react(old.id, "👍")).await.0, Ok(()));
    assert_eq!(ask(&mut chief, react(hidden.id, "👍")).await.0, Ok(()));
    let fresh = post(&mut chief, general, "après carol").await;
    assert_eq!(ask(&mut chief, react(fresh.id, "🎉")).await.0, Ok(()));
    let on_fresh = reaction_common::changed(
        &fresh,
        "🎉",
        chief_id,
        disvoice_protocol::ReactionChange::Added,
        1,
    );
    let received = collect_until(&mut carol, |message| *message == on_fresh).await;
    let about = |id| move |message: &ServerMessage| matches!(message, ServerMessage::ReactionChanged { message_id, .. } if *message_id == id);
    assert!(!received.iter().any(about(old.id)), "{received:?}");
    assert!(!received.iter().any(about(hidden.id)), "{received:?}");
    let received = collect_until(&mut bob, |message| *message == on_fresh).await;
    assert!(received.iter().any(about(old.id)), "{received:?}");
    assert!(!received.iter().any(about(hidden.id)), "{received:?}");
    // The removal for everyone follows the same filter, proven by a witness.
    for (id, text) in [(old.id, "👍"), (hidden.id, "👍"), (fresh.id, "🎉")] {
        let clear = ClientMessage::ClearReaction {
            message_id: id,
            emoji: emoji(text),
        };
        assert_eq!(ask(&mut chief, clear).await.0, Ok(()));
    }
    post(&mut chief, general, "témoin").await;
    let received = collect_until(&mut carol, policy_common::created_text("témoin")).await;
    assert_eq!(cleared(&received), [fresh.id]);
    server.shutdown().await;
}

/// Messages whose reaction was removed for everyone, in the order received.
fn cleared(received: &[ServerMessage]) -> Vec<disvoice_protocol::MessageId> {
    received
        .iter()
        .filter_map(|message| match message {
            ServerMessage::ReactionCleared { message_id, .. } => Some(*message_id),
            _ => None,
        })
        .collect()
}

/// F207: a reaction is neither an unread nor a mention, for the author of the
/// message as for the others.
#[tokio::test]
async fn a_reaction_is_neither_unread_nor_a_mention() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let bob_client = Client::new();
    let mut bob = bob_client.connect(address, "bob", None).await.unwrap();
    let general = channel_named(&bob, "général");
    let read = post(&mut alice, general, "lu par bob").await.id;
    bob.mark_read(general, read).await.unwrap();
    let own = post(&mut bob, general, "de bob").await.id;
    bob.close().await.unwrap();
    for id in [read, own] {
        assert_eq!(ask(&mut alice, react(id, "👍")).await.0, Ok(()));
    }
    let bob = bob_client.connect(address, "bob", None).await.unwrap();
    let unread = &bob.welcome().server.unread;
    assert!(
        !unread.iter().any(|count| count.channel_id == general),
        "{unread:?}"
    );
    server.shutdown().await;
}
