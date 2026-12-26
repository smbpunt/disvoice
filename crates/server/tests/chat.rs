//! Chat (F30–F35): real time, author and date, persistent and
//! paginated history, edit and deletion, unread counts.

mod common;
mod support;

use std::time::{Duration, Instant};

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::{Connection, ServerState};
use disvoice_protocol::{
    ChannelId, ChatMessage, ErrorCode, HistoryState, MessageBody, MessageId, ServerMessage,
    UnreadCount,
};
use support::{rejection, wait_for};

const CHANNELS: &str = "[[channels]]\nname = \"texte\"\ntype = \"text\"\n\
                        [[channels]]\nname = \"vocal\"\ntype = \"voice\"";

fn body(text: &str) -> MessageBody {
    MessageBody::new(text).unwrap()
}

fn first_channel(connection: &Connection) -> ChannelId {
    connection.welcome().server.channels[0].id
}

async fn created(connection: &mut Connection) -> ChatMessage {
    match wait_for(connection, |m| {
        matches!(m, ServerMessage::MessageCreated { .. })
    })
    .await
    {
        ServerMessage::MessageCreated { message } => message,
        other => unreachable!("{other:?}"),
    }
}

/// F30, F31, F35: a message reaches the others in under 500 ms,
/// with its author and date; the author receives it too. The chat of a
/// voice channel works like that of a text channel (F11).
#[tokio::test]
async fn message_reaches_others_within_500_ms() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let mut bob = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    for channel in alice.welcome().server.channels.clone() {
        let started = Instant::now();
        alice.send_message(channel.id, body("salut")).await.unwrap();
        let received = created(&mut bob).await;
        let elapsed = started.elapsed();
        eprintln!("message reçu par un autre client en {elapsed:?}");
        assert!(elapsed < Duration::from_millis(500), "{elapsed:?}");
        assert_eq!(received.channel_id, channel.id);
        assert_eq!(received.author_id, alice.welcome().user_id);
        assert_eq!(received.author_nickname.as_str(), "alice");
        assert!(received.created_at.0 > 1_700_000_000_000);
        assert_eq!(received.edited_at, None);
        assert_eq!(created(&mut alice).await, received);
    }
    let unknown = ChannelId::new(999).unwrap();
    assert_eq!(
        rejection(alice.send_message(unknown, body("perdu")).await),
        ErrorCode::NotFound
    );
    server.shutdown().await;
}

/// F32: the history survives the server restart and loads in
/// pages of 50, going back.
#[tokio::test]
async fn history_survives_restart_and_pages_by_fifty() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let alice = Client::new();
    let mut connection = alice
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let channel = first_channel(&connection);
    for index in 0..120 {
        connection
            .send_message(channel, body(&format!("message {index}")))
            .await
            .unwrap();
    }
    connection.close().await.unwrap();
    server.shutdown().await;

    let restarted = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut connection = alice
        .connect(restarted.local_addr(), "alice", None)
        .await
        .unwrap();
    let mut state = ServerState::from_welcome(connection.welcome());
    let mut sizes = Vec::new();
    let mut before = None;
    loop {
        let page = connection.fetch_history(channel, before).await.unwrap();
        sizes.push((page.messages.len(), page.older));
        state.add_history(channel, &page);
        match page.next_before() {
            Some(oldest) => before = Some(oldest),
            None => break,
        }
    }
    assert_eq!(
        sizes,
        [
            (50, HistoryState::More),
            (50, HistoryState::More),
            (20, HistoryState::Complete)
        ]
    );
    let bodies: Vec<String> = state
        .messages(channel)
        .iter()
        .map(|m| m.content.as_text().unwrap().body_text().to_owned())
        .collect();
    let expected: Vec<String> = (0..120).map(|i| format!("message {i}")).collect();
    assert_eq!(bodies, expected);
    assert!(state.history_complete(channel));
    restarted.shutdown().await;
}

/// F33, F34: the author edits (marks "modifié") and deletes their
/// messages; an admin deletes those of others but does not edit them;
/// a member does not touch the messages of others.
#[tokio::test]
async fn edit_and_delete_follow_the_roles_table() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let mut bob = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let channel = first_channel(&alice);
    alice.send_message(channel, body("premier")).await.unwrap();
    alice.send_message(channel, body("second")).await.unwrap();
    let first = created(&mut bob).await.id;
    let second = created(&mut bob).await.id;

    alice
        .edit_message(first, body("premier, corrigé"))
        .await
        .unwrap();
    let edited = wait_for(&mut bob, |m| {
        matches!(m, ServerMessage::MessageEdited { .. })
    })
    .await;
    let ServerMessage::MessageEdited { message } = edited else {
        unreachable!()
    };
    assert_eq!(
        message.content.as_text().unwrap().body_text(),
        "premier, corrigé"
    );
    assert!(message.edited_at.is_some());

    let forbidden = ErrorCode::Forbidden;
    assert_eq!(
        rejection(bob.edit_message(first, body("non")).await),
        forbidden
    );
    assert_eq!(rejection(bob.delete_message(first).await), forbidden);
    assert_eq!(
        rejection(chief.edit_message(first, body("non")).await),
        forbidden
    );

    chief.delete_message(first).await.unwrap();
    alice.delete_message(second).await.unwrap();
    for id in [first, second] {
        let deleted = wait_for(&mut bob, |m| {
            matches!(m, ServerMessage::MessageDeleted { .. })
        })
        .await;
        assert_eq!(
            deleted,
            ServerMessage::MessageDeleted {
                channel_id: channel,
                message_id: id
            }
        );
    }
    let page = bob.fetch_history(channel, None).await.unwrap();
    assert!(page.messages.is_empty());
    assert_eq!(
        rejection(alice.delete_message(second).await),
        ErrorCode::NotFound
    );
    server.shutdown().await;
}

/// F35: the unread counts per channel are in `welcome` and disappear after
/// `mark_read`; their own messages do not count.
#[tokio::test]
async fn unread_counts_are_kept_per_channel() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let bob_client = Client::new();
    // Bob connects a first time to exist on the server.
    let bob = bob_client
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    bob.close().await.unwrap();
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let channels = alice.welcome().server.channels.clone();
    for _ in 0..3 {
        alice
            .send_message(channels[0].id, body("pour bob"))
            .await
            .unwrap();
    }
    alice
        .send_message(channels[1].id, body("ailleurs"))
        .await
        .unwrap();

    let mut bob = bob_client
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    let unread = |channel_id, count| UnreadCount {
        mentions: 0,
        channel_id,
        count,
        everyone_mentions: 0,
        replies: 0,
    };
    assert_eq!(
        bob.welcome().server.unread,
        [unread(channels[0].id, 3), unread(channels[1].id, 1)]
    );
    assert!(alice.welcome().server.unread.is_empty());
    let mut state = ServerState::from_welcome(bob.welcome());
    assert_eq!(state.total_unread(), 4);

    let page = bob.fetch_history(channels[0].id, None).await.unwrap();
    let newest: MessageId = page.messages[0].id;
    bob.mark_read(channels[0].id, newest).await.unwrap();
    state.mark_read(channels[0].id, newest);
    assert_eq!(state.total_unread(), 1);
    assert_eq!(
        rejection(bob.mark_read(channels[1].id, newest).await),
        ErrorCode::NotFound
    );
    bob.close().await.unwrap();

    let bob = bob_client
        .connect(server.local_addr(), "bob", None)
        .await
        .unwrap();
    assert_eq!(bob.welcome().server.unread, [unread(channels[1].id, 1)]);
    server.shutdown().await;
}
