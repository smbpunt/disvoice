//! Chaque scénario tourne sur les deux stockages : mémoire et SQLite.

use disvoice_protocol::{ChannelKind, ChannelName, Nickname, Position, PublicKey};

use super::*;
use crate::auth::login::UserWriter;
use crate::layout::{ChannelDraft, ChannelWriter};
use crate::storage::SqliteStore;
use crate::storage::memory::MemoryStore;

trait Store: ChannelLookup + MessageReader + MessageWriter + ReadStateStore {}
impl<S: ChannelLookup + MessageReader + MessageWriter + ReadStateStore> Store for S {}

trait Setup: Store + UserWriter + ChannelWriter {}
impl<S: Store + UserWriter + ChannelWriter> Setup for S {}

/// Deux utilisateurs (alice, bob) et deux canaux.
fn prepare<S: Setup>(store: &mut S) -> (UserId, UserId, ChannelId, ChannelId) {
    let mut user = |key: u8, name: &str| {
        store
            .create_user(
                &PublicKey::from_bytes([key; 32]),
                &Nickname::new(name).unwrap(),
                Timestamp(0),
            )
            .unwrap()
            .id
    };
    let (alice, bob) = (user(1, "alice"), user(2, "bob"));
    let mut channel = |name: &str| {
        let draft = ChannelDraft {
            category_id: None,
            name: ChannelName::new(name).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
        };
        store.insert_channel(&draft).unwrap()
    };
    (alice, bob, channel("un"), channel("deux"))
}

fn post<S: Store>(store: &mut S, author: UserId, channel: ChannelId, text: &str) -> ChatMessage {
    let draft = MessageDraft {
        channel_id: channel,
        author_id: author,
        body: MessageBody::new(text).unwrap(),
        created_at: Timestamp(1_000),
    };
    send(store, &draft).unwrap()
}

fn member(user_id: UserId) -> Requester {
    Requester {
        user_id,
        role: Role::Member,
    }
}

fn admin(user_id: UserId) -> Requester {
    Requester {
        user_id,
        role: Role::Admin,
    }
}

fn messages_are_signed_and_editable_by_their_author<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let sent = post(&mut store, alice, channel, "bonjour");
    assert_eq!(sent.author_nickname.as_str(), "alice");
    assert_eq!(sent.created_at, Timestamp(1_000));
    assert_eq!(sent.edited_at, None);
    let body = MessageBody::new("bonjour à tous").unwrap();
    let error = edit(&mut store, admin(bob), sent.id, &body, Timestamp(2_000)).unwrap_err();
    assert!(matches!(error, ChatError::Forbidden(_)));
    let edited = edit(&mut store, member(alice), sent.id, &body, Timestamp(2_000)).unwrap();
    assert_eq!(edited.body, body);
    assert_eq!(edited.edited_at, Some(Timestamp(2_000)));
    let unknown = ChannelId::new(99).unwrap();
    let draft = MessageDraft {
        channel_id: unknown,
        ..MessageDraft {
            channel_id: channel,
            author_id: alice,
            body,
            created_at: Timestamp(0),
        }
    };
    assert!(matches!(send(&mut store, &draft), Err(ChatError::NotFound)));
}

fn deletion_by_author_or_admin<S: Setup>(mut store: S) {
    let (alice, bob, channel, _) = prepare(&mut store);
    let first = post(&mut store, alice, channel, "un");
    let second = post(&mut store, alice, channel, "deux");
    let error = delete(&mut store, member(bob), first.id).unwrap_err();
    assert!(matches!(error, ChatError::Forbidden(_)));
    assert_eq!(
        delete(&mut store, member(alice), first.id).unwrap(),
        channel
    );
    assert_eq!(delete(&mut store, admin(bob), second.id).unwrap(), channel);
    let error = delete(&mut store, admin(bob), second.id).unwrap_err();
    assert!(matches!(error, ChatError::NotFound));
    // Un identifiant supprimé n'est jamais réutilisé.
    assert!(post(&mut store, alice, channel, "trois").id > second.id);
}

fn history_pages_go_backwards_by_fifty<S: Setup>(mut store: S) {
    let (alice, _, channel, other) = prepare(&mut store);
    post(&mut store, alice, other, "ailleurs");
    let sent: Vec<MessageId> = (0..120)
        .map(|i| post(&mut store, alice, channel, &format!("m{i}")).id)
        .collect();
    let (first, state) = history(&store, channel, None).unwrap();
    assert_eq!(state, HistoryState::More);
    assert_eq!(first.len(), 50);
    assert_eq!(first[0].id, sent[119]);
    let (second, state) = history(&store, channel, Some(first[49].id)).unwrap();
    assert_eq!((second.len(), state), (50, HistoryState::More));
    assert_eq!(second[0].id, sent[69]);
    let (third, state) = history(&store, channel, Some(second[49].id)).unwrap();
    assert_eq!((third.len(), state), (20, HistoryState::Complete));
    assert_eq!(third[19].id, sent[0]);
    let unknown = ChannelId::new(99).unwrap();
    assert!(matches!(
        history(&store, unknown, None),
        Err(ChatError::NotFound)
    ));
}

fn unread_counts_follow_mark_read<S: Setup>(mut store: S) {
    let (alice, bob, channel, other) = prepare(&mut store);
    let ids: Vec<MessageId> = (0..3)
        .map(|i| post(&mut store, alice, channel, &format!("m{i}")).id)
        .collect();
    post(&mut store, bob, channel, "de bob");
    let elsewhere = post(&mut store, alice, other, "ailleurs").id;
    let count = |channel_id, count| UnreadCount { channel_id, count };
    assert_eq!(
        store.unread_counts(bob).unwrap(),
        [count(channel, 3), count(other, 1)]
    );
    assert!(store.unread_counts(alice).unwrap() == [count(channel, 1)]);
    mark_read(&mut store, bob, channel, ids[1]).unwrap();
    // Revenir en arrière ne fait pas réapparaître de non-lus.
    mark_read(&mut store, bob, channel, ids[0]).unwrap();
    assert_eq!(
        store.unread_counts(bob).unwrap(),
        [count(channel, 1), count(other, 1)]
    );
    let error = mark_read(&mut store, bob, channel, elsewhere).unwrap_err();
    assert!(matches!(error, ChatError::NotFound));
    mark_read(&mut store, bob, other, elsewhere).unwrap();
    assert_eq!(store.unread_counts(bob).unwrap(), [count(channel, 1)]);
}

fn sqlite() -> SqliteStore {
    SqliteStore::open_in_memory().unwrap()
}

#[test]
fn messages_are_signed_and_editable_by_their_author_in_memory() {
    messages_are_signed_and_editable_by_their_author(MemoryStore::default());
}

#[test]
fn messages_are_signed_and_editable_by_their_author_in_sqlite() {
    messages_are_signed_and_editable_by_their_author(sqlite());
}

#[test]
fn deletion_by_author_or_admin_in_memory() {
    deletion_by_author_or_admin(MemoryStore::default());
}

#[test]
fn deletion_by_author_or_admin_in_sqlite() {
    deletion_by_author_or_admin(sqlite());
}

#[test]
fn history_pages_go_backwards_by_fifty_in_memory() {
    history_pages_go_backwards_by_fifty(MemoryStore::default());
}

#[test]
fn history_pages_go_backwards_by_fifty_in_sqlite() {
    history_pages_go_backwards_by_fifty(sqlite());
}

#[test]
fn unread_counts_follow_mark_read_in_memory() {
    unread_counts_follow_mark_read(MemoryStore::default());
}

#[test]
fn unread_counts_follow_mark_read_in_sqlite() {
    unread_counts_follow_mark_read(sqlite());
}
