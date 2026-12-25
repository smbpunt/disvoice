//! The statements of the chat stay prepared from one use to the next.

use disvoice_protocol::{ChannelId, MessageBody, MessageId, Nickname, PublicKey, Timestamp};
use rusqlite::StatementStatus;

use super::SqliteStore;
use super::chat::MESSAGE_COLUMNS;
use crate::auth::login::UserWriter;
use crate::chat::{MessageDraft, MessageLocator, MessageReader, MessageWriter};

/// Store with a channel, a member and these messages.
fn store_with_messages(count: usize) -> (SqliteStore, ChannelId, Vec<MessageId>) {
    let mut store = SqliteStore::open_in_memory().unwrap();
    let nickname = Nickname::new("alice").unwrap();
    let alice = store
        .create_user(&PublicKey::from_bytes([1; 32]), &nickname, Timestamp(0))
        .unwrap();
    store
        .connection
        .execute(
            "INSERT INTO channels (id, name, kind, position) VALUES (1, 'x', 'text', 0)",
            [],
        )
        .unwrap();
    let channel_id = ChannelId::new(1).unwrap();
    let draft = MessageDraft {
        channel_id,
        author_id: alice.id,
        body: Some(MessageBody::new("bonjour").unwrap()),
        created_at: Timestamp(0),
        reply_to: None,
    };
    let ids = (0..count)
        .map(|_| store.insert_message(&draft).unwrap())
        .collect();
    (store, channel_id, ids)
}

/// Uses and new preparations of the kept statement of `sql`.
fn uses(store: &SqliteStore, sql: &str) -> (i32, i32) {
    let statement = store.connection.prepare_cached(sql).unwrap();
    let count = |status| statement.get_status(status);
    (
        count(StatementStatus::Run),
        count(StatementStatus::RePrepare),
    )
}

/// The same statement serves every reading, and SQLite never prepares it
/// again although its value changes each time.
#[test]
fn a_kept_statement_is_never_prepared_again() {
    let (store, channel, ids) = store_with_messages(20);
    for id in &ids {
        assert!(store.message(*id).unwrap().is_some());
        assert_eq!(store.message_channel(*id).unwrap(), Some(channel));
        store.messages_before(channel, Some(*id), None, 5).unwrap();
    }
    let by_id = format!("{MESSAGE_COLUMNS} WHERE m.id = ?1");
    assert_eq!(uses(&store, &by_id), (20, 0));
    let channel_of = "SELECT channel_id FROM messages WHERE id = ?1";
    assert_eq!(uses(&store, channel_of), (20, 0));
}

/// Reading the channel of a message does not read the rest of it.
#[test]
fn the_channel_of_an_unknown_message_is_none() {
    let (store, _, ids) = store_with_messages(1);
    let unknown = MessageId::new(ids[0].get() + 1).unwrap();
    assert_eq!(store.message_channel(unknown).unwrap(), None);
    let by_id = format!("{MESSAGE_COLUMNS} WHERE m.id = ?1");
    assert_eq!(uses(&store, &by_id), (0, 0));
}
