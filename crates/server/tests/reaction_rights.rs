//! Réactions contre un vrai serveur, côté droits et lecteurs (F206, F207,
//! F55, F74, F110) : pastilles de l'historique et leur ordre, message
//! illisible (`not_found`, invité compris), diffusions filtrées par
//! le plancher et le canal réservé, réaction qui n'est ni un non-lu ni une
//! modification.

mod common;
mod policy_common;
mod reaction_common;
mod support;
mod voice_common;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{ChannelAudience, ClientMessage, ErrorCode, OwnReaction, ServerMessage};
use policy_common::{ask, channel_named, collect_until, post};
use reaction_common::{CHANNELS, emoji, latest_page, pastilles, react, unreact};
use voice_common::{Member, start_with_admin};

const REACTED: OwnReaction = OwnReaction::Reacted;
const NONE: OwnReaction = OwnReaction::None;

fn seen(text: &str, count: u32, own: OwnReaction) -> (String, u32, OwnReaction) {
    (text.to_owned(), count, own)
}

/// F206 : l'historique porte les pastilles de chaque message, rangées par
/// la plus ancienne réaction encore présente, avec « j'ai réagi » propre
/// au demandeur ; une réaction ne modifie pas le message.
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
    // Pastilles dans l'ordre des messages, du plus récent au plus ancien.
    let order: Vec<_> = reactions
        .iter()
        .map(|reaction| reaction.message_id)
        .collect();
    assert_eq!(order, [second, first, first]);
    assert_eq!(pastilles(&reactions, second), [seen("🔥", 1, NONE)]);
    assert_eq!(
        pastilles(&reactions, first),
        [seen("🎉", 2, REACTED), seen("👍", 1, REACTED)]
    );
    // Bob, le premier sous 🎉, se retire : 👍 devient la plus ancienne.
    assert_eq!(ask(&mut bob, unreact(first, "🎉")).await.0, Ok(()));
    let (_, reactions) = latest_page(&mut bob, general).await;
    assert_eq!(
        pastilles(&reactions, first),
        [seen("👍", 1, NONE), seen("🎉", 1, NONE)]
    );
    assert_eq!(pastilles(&reactions, second), [seen("🔥", 1, REACTED)]);
    server.shutdown().await;
}

/// F55, F74 : message inconnu, d'un canal réservé pour un membre, ou
/// antérieur à l'arrivée en « depuis l'arrivée » : `not_found` pour toutes
/// les requêtes de réaction, comme pour un message qui n'existe pas.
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
    // L'admin, arrivé avant, réagit au message que carol ne lit pas.
    assert_eq!(ask(&mut chief, react(old, "👍")).await.0, Ok(()));
    server.shutdown().await;
}

/// F110 : un membre invité dans le vocal d'un canal réservé reçoit
/// `not_found` pour un message de son chat comme pour un identifiant
/// inconnu, `forbidden` pour la liste des épinglés du canal, et ne reçoit
/// ni ses réactions ni ses épingles.
#[tokio::test]
async fn a_guest_does_not_react_in_the_reserved_chat() {
    let admin_client = Client::new();
    let server = start_with_admin(&admin_client).await;
    let (lobby, reserved) = (server.lobby, server.other);
    let mut chief = Member::connect_as(&server, admin_client.twin(), "chef").await;
    chief
        .connection
        .set_channel_audience(reserved, ChannelAudience::Admins)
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
    // Ni réaction, ni retrait pour tous, ni épingle, ni désépingle.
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

/// Réponses de l'invité aux six requêtes adressées par `message_id`.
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

/// F55, F74, F207, F210 : une réaction, ou son retrait pour tous, n'atteint
/// que ceux qui peuvent lire le message : ni le membre arrivé après lui, ni
/// un membre pour un canal réservé ; le lecteur arrivé après la reçoit pour
/// un message récent.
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
    // Le retrait pour tous suit le même filtre, prouvé par un témoin.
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

/// Messages dont une réaction a été retirée pour tous, dans l'ordre reçu.
fn cleared(received: &[ServerMessage]) -> Vec<disvoice_protocol::MessageId> {
    received
        .iter()
        .filter_map(|message| match message {
            ServerMessage::ReactionCleared { message_id, .. } => Some(*message_id),
            _ => None,
        })
        .collect()
}

/// F207 : une réaction n'est ni un non-lu ni une mention, pour l'auteur du
/// message comme pour les autres.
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
