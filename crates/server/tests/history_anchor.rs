//! Historique ancré du protocole 5 (F214) contre un vrai serveur : quatre
//! ancres et leurs deux états, refus de `around`, bornes supprimées, rien
//! de révélé d'un canal réservé ni d'avant l'arrivée, page bornée en
//! octets, texte cité compris ; les requêtes des tâches suivantes
//! répondent `invalid_state` en attendant.

mod common;
mod policy_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_client_core::{Connection, HistoryPage};
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, Emoji, ErrorCode, HistoryAnchor, HistoryState,
    MAX_MESSAGE_CHARS, MAX_PAGE_BYTES, MessageId, PinState, SearchQuery, SearchScope,
    ServerMessage,
};
use policy_common::{ask, channel_named, post};
use support::{rejection, wait_for};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
                        [[channels]]\nname = \"autre\"\ntype = \"text\"\n";

const MORE: HistoryState = HistoryState::More;
const DONE: HistoryState = HistoryState::Complete;

/// Identifiants de la page, du plus ancien au plus récent.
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

/// Page reçue telle que le serveur l'envoie ; sa trame, le JSON du
/// message, tient dans `MAX_PAGE_BYTES`. Rend ses messages, du plus récent
/// au plus ancien, et ses deux états.
async fn raw_page(
    connection: &mut Connection,
    channel_id: ChannelId,
    anchor: HistoryAnchor,
) -> (Vec<ChatMessage>, HistoryState, HistoryState) {
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    connection.send(request).await.unwrap();
    let page = wait_for(connection, |message| {
        matches!(message, ServerMessage::History { .. })
    })
    .await;
    let bytes = serde_json::to_string(&page).unwrap().len();
    assert!(bytes <= MAX_PAGE_BYTES, "{bytes} octets");
    let ServerMessage::History {
        messages,
        older,
        newer,
        reactions,
        ..
    } = page
    else {
        unreachable!()
    };
    // Rien de ce qui viendra plus tard n'est encore servi.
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

/// `latest`, `before`, `after` et `around`, avec leurs deux états.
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
    // `after` rend les messages qui suivent immédiatement.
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

/// `around` exige un message lisible du canal ; `before` et `after` sur un
/// message supprimé rendent la suite.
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
    // « Depuis l'arrivée » : sous le plancher de bob.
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

/// 50 messages de 2 000 caractères de 4 octets : la trame reste sous
/// `MAX_PAGE_BYTES` (48 Kio, donc sous 64 Kio), et `around` garde le
/// message visé.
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

/// Réponses de 2 000 caractères de 4 octets citant un message aussi long :
/// le texte cité compte dans le budget de la page, qui garde moins de
/// messages qu'une page sans citation et reste sous `MAX_PAGE_BYTES`.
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
            body: policy_common::body(&long),
            reply_to: Some(target),
        };
        assert_eq!(ask(&mut alice, request).await.0, Ok(()));
    }
    let (messages, older, _) = raw_page(&mut alice, general, HistoryAnchor::Latest).await;
    assert_eq!(older, MORE);
    assert!(!messages.is_empty());
    assert!(messages.iter().all(|message| message.reply.is_some()));
    // Sans le texte cité, deux fois plus de messages tiendraient : la page
    // en garde au plus la moitié, plus un.
    let alone = MAX_PAGE_BYTES / (long.len() + 100);
    assert!(
        messages.len() <= alone / 2 + 1,
        "{} messages",
        messages.len()
    );
    server.shutdown().await;
}

/// `around` par un membre sur un message d'un canal réservé : même réponse
/// que pour un message inexistant, qu'il le demande par le canal réservé
/// ou par un canal public.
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

/// Sous le plancher d'un canal « depuis l'arrivée », `before` et `after`
/// rendent la même page, `older` et `newer` compris, que la borne existe
/// ou non.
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

/// Réactions, épingles et recherche : `invalid_state` tant que leur tâche
/// n'est pas livrée, même pour un admin.
#[tokio::test]
async fn later_requests_answer_invalid_state() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let general = channel_named(&chief, "général");
    let message_id = post(&mut chief, general, "cible").await.id;
    let emoji = Emoji::new("👍").unwrap();
    let requests = [
        ClientMessage::AddReaction { message_id, emoji },
        ClientMessage::RemoveReaction { message_id, emoji },
        ClientMessage::ClearReaction { message_id, emoji },
        ClientMessage::FetchReactors { message_id, emoji },
        ClientMessage::PinMessage { message_id },
        ClientMessage::UnpinMessage { message_id },
        ClientMessage::FetchPins {
            channel_id: general,
            before: None,
        },
        ClientMessage::SearchMessages {
            scope: SearchScope::Server,
            query: SearchQuery::new("cible").unwrap(),
            before: None,
        },
    ];
    for request in requests {
        let (answer, _) = ask(&mut chief, request.clone()).await;
        assert_eq!(answer, Err(ErrorCode::InvalidState), "{request:?}");
    }
    // La session reste ouverte.
    assert_eq!(
        ascending(&fetch(&mut chief, general, HistoryAnchor::Latest).await),
        [message_id]
    );
    server.shutdown().await;
}
