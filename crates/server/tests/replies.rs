//! Replies against a real server (F211 to F215): targeted message refused,
//! quoted message chosen for each reader live and in the history,
//! edited reply, deleted quoted message, and `replies` counter.
//!
//! Known limit, not tested here: a `delete_message` of the quoted message
//! handled between the read of a reply in the database and its broadcast can make
//! `message_deleted` arrive before a `message_created` (or
//! `message_edited`) that still carries the quoted text. Only readers who
//! could read the quoted message receive it, and the text disappears on
//! reload (see the known limits of V1.5 in `PROTOCOL.md`).

mod common;
mod policy_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_client_core::Connection;
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, ErrorCode, MessageId, Reply, ServerMessage, UnreadCount,
};
use policy_common::{ask, body, channel_named, collect_until, post};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n\
                        [[channels]]\nname = \"autre\"\ntype = \"text\"\n";

fn reply_request(channel_id: ChannelId, text: &str, target: MessageId) -> ClientMessage {
    ClientMessage::SendMessage {
        channel_id,
        content: disvoice_protocol::OutgoingContent::text(body(text)),
        reply_to: Some(target),
    }
}

/// Replies to `target` and returns the reply as the author receives it.
async fn reply(
    connection: &mut Connection,
    channel: ChannelId,
    text: &str,
    target: MessageId,
) -> ChatMessage {
    connection
        .send(reply_request(channel, text, target))
        .await
        .unwrap();
    created(connection, text).await
}

/// `message_created` of this text, received by this session.
async fn created(connection: &mut Connection, text: &str) -> ChatMessage {
    let wanted = |message: &ServerMessage| {
        matches!(message, ServerMessage::MessageCreated { message }
            if message.content.as_text().unwrap().body_text() == text)
    };
    match collect_until(connection, wanted).await.pop() {
        Some(ServerMessage::MessageCreated { message }) => message,
        other => unreachable!("{other:?}"),
    }
}

/// `message_edited` of this message, received by this session.
async fn edited(connection: &mut Connection, id: MessageId) -> ChatMessage {
    let wanted = |message: &ServerMessage| matches!(message, ServerMessage::MessageEdited { message } if message.id == id);
    match collect_until(connection, wanted).await.pop() {
        Some(ServerMessage::MessageEdited { message }) => message,
        other => unreachable!("{other:?}"),
    }
}

/// Available quoted message.
fn quoting(message: &ChatMessage) -> Option<Reply> {
    Some(Reply::Available {
        message_id: message.id,
        author_id: message.author_id,
        author_nickname: message.author_nickname.clone(),
        content: disvoice_protocol::QuotedContent::of(&message.content),
    })
}

/// Quoted message of reply `id`, reloaded from the history.
async fn reloaded(connection: &mut Connection, channel: ChannelId, id: MessageId) -> Option<Reply> {
    let page = connection.fetch_history(channel, None).await.unwrap();
    page.messages
        .into_iter()
        .find(|message| message.id == id)
        .expect("reply in the page")
        .reply
}

/// Unread counts of a channel announced at connection: (messages, `@nickname`,
/// `@tous`, replies).
fn unread_of(connection: &Connection, channel: ChannelId) -> (u64, u64, u64, u64) {
    connection
        .welcome()
        .server
        .unread
        .iter()
        .find(|count| count.channel_id == channel)
        .map_or(
            (0, 0, 0, 0),
            |UnreadCount {
                 count,
                 mentions,
                 everyone_mentions,
                 replies,
                 ..
             }| (*count, *mentions, *everyone_mentions, *replies),
        )
}

/// F211: a message of another channel, deleted, unknown or under the
/// floor of the author of the reply: `not_found`, and nothing is sent.
#[tokio::test]
async fn unreadable_targets_are_not_found() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let (general, other) = (
        channel_named(&alice, "général"),
        channel_named(&alice, "autre"),
    );
    let before_bob = post(&mut alice, general, "avant bob").await;
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();
    let elsewhere = post(&mut alice, other, "ailleurs").await;
    let gone = post(&mut alice, general, "supprimé").await;
    alice.delete_message(gone.id).await.unwrap();
    let unknown = MessageId::new(9_999).unwrap();
    for target in [elsewhere.id, gone.id, before_bob.id, unknown] {
        let (answer, received) = ask(&mut bob, reply_request(general, "non", target)).await;
        assert_eq!(answer, Err(ErrorCode::NotFound), "{target}");
        let sent = |message: &ServerMessage| {
            matches!(message, ServerMessage::MessageCreated { message }
                if message.content.as_text().unwrap().body_text() == "non")
        };
        assert!(!received.iter().any(sent), "{received:?}");
    }
    // Alice, who arrived before, can reply to this message, and to herself.
    let own = reply(&mut alice, general, "je précise", before_bob.id).await;
    assert_eq!(own.reply, quoting(&before_bob));
    server.shutdown().await;
}

/// F212, F213, F55: carol replies to a message predating the arrival of
/// bob; alice receives the quoted text, bob `unavailable`, live as in
/// the history, and likewise when the reply is edited. Once the
/// quoted message is deleted, it is `unavailable` for everyone on reload.
#[tokio::test]
async fn each_reader_gets_the_quote_he_may_read() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Client::new().connect(address, "alice", None).await.unwrap();
    let mut carol = Client::new().connect(address, "carol", None).await.unwrap();
    let general = channel_named(&alice, "général");
    let question = post(&mut alice, general, "**question** ||secrète||").await;
    let mut bob = Client::new().connect(address, "bob", None).await.unwrap();

    let answer = reply(&mut carol, general, "réponse", question.id).await;
    assert_eq!(answer.reply, quoting(&question));
    assert_eq!(
        created(&mut alice, "réponse").await.reply,
        quoting(&question)
    );
    let seen_by_bob = created(&mut bob, "réponse").await;
    assert_eq!(seen_by_bob.reply, Some(Reply::Unavailable));
    assert_eq!(
        reloaded(&mut bob, general, answer.id).await,
        Some(Reply::Unavailable)
    );
    assert_eq!(
        reloaded(&mut alice, general, answer.id).await,
        quoting(&question)
    );

    // Edited reply: same quoted message, same choice per reader.
    carol
        .edit_message(answer.id, body("réponse modifiée"))
        .await
        .unwrap();
    let for_alice = edited(&mut alice, answer.id).await;
    assert_eq!(
        (
            for_alice.content.as_text().unwrap().body_text(),
            for_alice.reply
        ),
        ("réponse modifiée", quoting(&question))
    );
    assert_eq!(
        edited(&mut bob, answer.id).await.reply,
        Some(Reply::Unavailable)
    );

    // Edited quoted message: the reloaded reply follows its new text.
    alice
        .edit_message(question.id, body("question corrigée"))
        .await
        .unwrap();
    let corrected = edited(&mut alice, question.id).await;
    assert_eq!(
        reloaded(&mut carol, general, answer.id).await,
        quoting(&corrected)
    );

    alice.delete_message(question.id).await.unwrap();
    for reader in [&mut alice, &mut bob, &mut carol] {
        assert_eq!(
            reloaded(reader, general, answer.id).await,
            Some(Reply::Unavailable)
        );
    }
    server.shutdown().await;
}

/// Reconnects `client` under this nickname: its welcome carries the unread counts
/// recomputed by the server.
async fn reconnect(client: &Client, server: std::net::SocketAddr, nickname: &str) -> Connection {
    client.connect(server, nickname, None).await.unwrap()
}

/// F215: the author of the quoted message, offline, finds the reply in
/// `replies`; a reply that mentions them (`@nickname` or `@tous`) counts
/// only once, as a mention; a reply edited to
/// mention them goes from `replies` to `mentions`; neither a reply to another,
/// nor their own reply, posted after their last read message; nothing more
/// once the quoted message is deleted.
#[tokio::test]
async fn replies_are_counted_for_the_quoted_author_offline() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let (alice_client, bob_client) = (Client::new(), Client::new());
    let mut alice = reconnect(&alice_client, address, "alice").await;
    let mut bob = reconnect(&bob_client, address, "bob").await;
    let general = channel_named(&alice, "général");
    let question = post(&mut alice, general, "question").await;
    let from_bob = post(&mut bob, general, "de bob").await;
    alice.mark_read(general, from_bob.id).await.unwrap();
    // After their last read message: only their quality of author excludes it.
    let own = reply(&mut alice, general, "je me réponds", question.id).await;
    alice.close().await.unwrap();

    reply(&mut bob, general, "réponse", question.id).await;
    reply(&mut bob, general, "@alice voilà", question.id).await;
    reply(&mut chief, general, "@tous on en parle", question.id).await;
    let to_edit = reply(&mut bob, general, "à modifier", question.id).await;
    bob.mark_read(general, to_edit.id).await.unwrap();
    // Bob replies to himself after his last read message.
    reply(&mut bob, general, "à moi-même", from_bob.id).await;
    reply(&mut bob, general, "à elle-même", own.id).await;
    let alice = reconnect(&alice_client, address, "alice").await;
    assert_eq!(unread_of(&alice, general), (6, 1, 1, 3));
    alice.close().await.unwrap();

    bob.edit_message(to_edit.id, body("@alice à modifier"))
        .await
        .unwrap();
    edited(&mut bob, to_edit.id).await;
    let mut alice = reconnect(&alice_client, address, "alice").await;
    assert_eq!(unread_of(&alice, general), (6, 2, 1, 2));
    reply(&mut alice, general, "pour bob", from_bob.id).await;
    bob.close().await.unwrap();
    let bob = reconnect(&bob_client, address, "bob").await;
    assert_eq!(
        unread_of(&bob, general),
        (1, 0, 0, 1),
        "not the reply to oneself"
    );

    alice.delete_message(question.id).await.unwrap();
    alice.close().await.unwrap();
    let alice = reconnect(&alice_client, address, "alice").await;
    assert_eq!(unread_of(&alice, general), (6, 2, 1, 1));
    server.shutdown().await;
}

/// F215, F116: a demoted admin no longer reads the reserved channel where
/// their message was replied to: the reply no longer counts for them.
#[tokio::test]
async fn replies_skip_an_author_who_can_no_longer_read_the_channel() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let channels = format!(
        "{CHANNELS}[[channels]]\nname = \"secret\"\ntype = \"text\"\naudience = \"admins\"\n"
    );
    let server = start_server(config_with_admin(&admin, &channels), data.path()).await;
    let address = server.local_addr();
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let alice_client = Client::new();
    let mut alice = alice_client.connect(address, "alice", None).await.unwrap();
    let alice_id = alice.welcome().user_id;
    chief.set_role(alice_id, Role::Admin).await.unwrap();
    let (alice_secret, general) = (
        channel_named(&chief, "secret"),
        channel_named(&chief, "général"),
    );
    let question = post(&mut alice, alice_secret, "entre admins").await;
    let public = post(&mut alice, general, "pour tous").await;
    alice.close().await.unwrap();
    reply(&mut chief, alice_secret, "réponse réservée", question.id).await;
    reply(&mut chief, general, "réponse publique", public.id).await;

    let alice = alice_client.connect(address, "alice", None).await.unwrap();
    assert_eq!(unread_of(&alice, alice_secret), (1, 0, 0, 1));
    alice.close().await.unwrap();
    chief.set_role(alice_id, Role::Member).await.unwrap();
    let alice = alice_client.connect(address, "alice", None).await.unwrap();
    assert_eq!(unread_of(&alice, alice_secret), (0, 0, 0, 0));
    assert_eq!(unread_of(&alice, general), (1, 0, 0, 1));
    server.shutdown().await;
}
