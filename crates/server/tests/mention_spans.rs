//! Mentions that follow (T104, F281, F282), against a real server: a span
//! designates an identity and shows its current nickname, whatever renames
//! and retakes; it follows edits, deletions and quotes.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod support;

use common::{Client, config, start_server};
use disvoice_protocol::{
    ChatMessage, ClientMessage, History, HistoryAnchor, MentionSet, MentionSpans, MentionedUsers,
    Reply, ServerMessage, UserId,
};
use files_common::Session;
use profile_common::{GENERAL, is_renamed, post_reply, rename_self};
use rusqlite::Connection;

/// Spans of a message as (start, length, user, nickname).
fn spans(message: &ChatMessage) -> Vec<(u64, u64, UserId, String)> {
    places(message.content.as_text().unwrap().mention_spans())
}

/// Spans of a text as (start, length, user, nickname).
fn places(list: &MentionSpans) -> Vec<(u64, u64, UserId, String)> {
    list.as_slice()
        .iter()
        .map(|span| {
            let nickname = span.nickname.as_str().to_owned();
            (span.start.get(), span.length.get(), span.user_id, nickname)
        })
        .collect()
}

fn users(ids: &[UserId]) -> MentionSet {
    MentionSet::Users {
        users: MentionedUsers::new(ids.to_vec()).unwrap(),
    }
}

/// Latest page of the first channel.
async fn latest(session: &mut Session) -> Vec<ChatMessage> {
    let channel_id = session.server.channels[0].id;
    let anchor = HistoryAnchor::Latest;
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    session.ask(request).await.0.unwrap();
    let page = session
        .wait_for(|m| matches!(m, ServerMessage::History(_)))
        .await;
    let ServerMessage::History(History { messages, .. }) = page else {
        unreachable!()
    };
    messages
}

/// Message `id` read in the latest page.
async fn read(session: &mut Session, id: disvoice_protocol::MessageId) -> ChatMessage {
    let page = latest(session).await;
    page.into_iter()
        .find(|m| m.id == id)
        .expect("message in the page")
}

/// Unread `@nickname` mentions of the first channel announced at login.
fn unread_mentions(session: &Session) -> u64 {
    let channel = session.server.channels[0].id;
    let count = session
        .server
        .unread
        .iter()
        .find(|c| c.channel_id == channel);
    count.map_or(0, |count| count.mentions)
}

/// A mention written before a rename keeps its span, shows the new
/// nickname, stays a mention and still counts for its target (F281).
#[tokio::test]
async fn a_rename_keeps_the_span_and_the_mention() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let bob_client = Client::new();
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let bob_id = bob.user_id;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("salut @Bob !"), &[])
        .await
        .unwrap();
    assert_eq!(spans(&sent), [(6, 4, bob_id, "bob".to_owned())]);
    assert_eq!(sent.mentions, users(&[bob_id]));

    let (answer, _) = rename_self(&mut bob, "Robert").await;
    assert_eq!(answer, Ok(()));
    alice.wait_for(|m| is_renamed(m, bob_id, "Robert")).await;
    let old = read(&mut alice, sent.id).await;
    assert_eq!(old.content.as_text().unwrap().body_text(), "salut @Bob !");
    assert_eq!(spans(&old), [(6, 4, bob_id, "Robert".to_owned())]);
    assert_eq!(old.mentions, users(&[bob_id]));
    drop(bob);
    let bob = Session::open(address, &bob_client, "bob").await;
    assert_eq!(unread_mentions(&bob), 1);
    server.shutdown().await;
}

/// A nickname left by bob and taken by carol: the old message still
/// designates bob; a message written after the retake designates carol
/// (F282).
#[tokio::test]
async fn a_retaken_nickname_moves_no_mention() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let before = alice.send(general, Some("@bob ?"), &[]).await.unwrap();
    assert_eq!(rename_self(&mut bob, "robert").await.0, Ok(()));
    assert_eq!(rename_self(&mut carol, "bob").await.0, Ok(()));
    alice
        .wait_for(|m| is_renamed(m, carol.user_id, "bob"))
        .await;
    let after = alice.send(general, Some("@bob !"), &[]).await.unwrap();

    let old = read(&mut alice, before.id).await;
    assert_eq!(spans(&old), [(0, 4, bob.user_id, "robert".to_owned())]);
    assert_eq!(old.mentions, users(&[bob.user_id]));
    assert_eq!(spans(&after), [(0, 4, carol.user_id, "bob".to_owned())]);
    assert_eq!(after.mentions, users(&[carol.user_id]));
    server.shutdown().await;
}

/// An edit recomputes the spans; a quote carries the spans of the quoted
/// message with the current nickname; a deletion takes the spans away.
#[tokio::test]
async fn spans_follow_edits_quotes_and_deletions() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let (alice_id, bob_id) = (alice.user_id, bob.user_id);
    let general = alice.channel("général");
    let sent = alice.send(general, Some("@bob"), &[]).await.unwrap();
    let edited = alice
        .edit(sent.id, Some("😀 @alice et @bob"), &[])
        .await
        .unwrap();
    let expected = [
        (2, 6, alice_id, "alice".to_owned()),
        (12, 4, bob_id, "bob".to_owned()),
    ];
    assert_eq!(spans(&edited), expected);
    assert_eq!(edited.mentions, users(&[bob_id]));

    assert_eq!(rename_self(&mut bob, "bobby").await.0, Ok(()));
    let reply = post_reply(&mut bob, "oui ?", Some(sent.id)).await;
    let Some(Reply::Available { content, .. }) = &reply.reply else {
        panic!("quoted message expected: {:?}", reply.reply);
    };
    let quoted = places(content.as_text().unwrap().mention_spans());
    assert_eq!(quoted[1], (12, 4, bob_id, "bobby".to_owned()));
    assert_eq!(quoted.len(), 2);

    let delete = ClientMessage::DeleteMessage {
        message_id: sent.id,
    };
    alice.ask(delete).await.0.unwrap();
    server.shutdown().await;
    let database = Connection::open(data.path().join("disvoice.sqlite")).unwrap();
    let left: i64 = database
        .query_row("SELECT COUNT(*) FROM mention_spans", [], |row| row.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

/// A nickname may hold `@` and a space: `@ab @cd` designates « ab @cd »
/// only, the message is sent and read again (no overlapping spans).
#[tokio::test]
async fn an_at_inside_a_nickname_gives_no_overlapping_span() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let long = Session::open(address, &Client::new(), "ab @cd").await;
    let short = Session::open(address, &Client::new(), "cd").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("@ab @cd puis @cd"), &[])
        .await
        .unwrap();
    let expected = [
        (0, 7, long.user_id, "ab @cd".to_owned()),
        (13, 3, short.user_id, "cd".to_owned()),
    ];
    assert_eq!(spans(&sent), expected);
    assert_eq!(read(&mut alice, sent.id).await, sent);
    server.shutdown().await;
}
