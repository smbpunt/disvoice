//! The chat of a direct message against a real server (F316, F317): the
//! requests of the channels work there, with its four differences: `@tous`
//! is plain text, only participants are mentioned, every participant pins,
//! no admin has more rights. Files go through the quotas but never through
//! the setting of the channels, and no GIF enters the library.

mod common;
mod direct_common;
mod files_common;
mod gifs_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use direct_common::direct_with;
use disvoice_protocol::{
    ChatMessage, ClientMessage, Emoji, ErrorCode, MAX_PINS_PER_CHANNEL, MentionSet, MessageBody,
    MessageId, OutgoingContent, QuotaScope, Reply, SearchQuery, SearchScope, ServerMessage,
    UploadIds,
};
use files_common::{Session, file};
use gifs_common::{gif_bytes, names, post_gif};
use storage_common::{fetch, quotas, set_limits, start_server};

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\nsend_files = []\n";

async fn ask(session: &mut Session, request: ClientMessage) -> Result<(), ErrorCode> {
    session.ask(request).await.0
}

/// Alice edits `first`, Bob reacts to it and replies; the reply.
async fn edit_react_reply(
    alice: &mut Session,
    bob: &mut Session,
    first: &ChatMessage,
) -> ChatMessage {
    let edited = alice
        .edit(first.id, Some("bonjour bob"), &[])
        .await
        .unwrap();
    assert!(edited.edited_at.is_some());
    let emoji = Emoji::new("👍").unwrap();
    let react = ClientMessage::AddReaction {
        message_id: first.id,
        emoji,
    };
    assert_eq!(ask(bob, react).await, Ok(()));
    let body = Some(MessageBody::new("salut").unwrap());
    let reply = ClientMessage::SendMessage {
        channel_id: first.channel_id,
        content: OutgoingContent::new(body, UploadIds::default()).unwrap(),
        reply_to: Some(first.id),
    };
    assert_eq!(ask(bob, reply).await, Ok(()));
    let created = bob
        .wait_for(|m| matches!(m, ServerMessage::MessageCreated { .. }))
        .await;
    let ServerMessage::MessageCreated { message } = created else {
        unreachable!()
    };
    let Some(Reply::Available { message_id, .. }) = message.reply else {
        panic!("quoted message expected: {:?}", message.reply);
    };
    assert_eq!(message_id, first.id);
    message
}

/// F316: edit, react, reply, search and delete in a direct message.
#[tokio::test]
async fn the_chat_requests_work_in_a_direct_message() {
    let data = tempfile::tempdir().unwrap();
    let config = config_with_admin(&Client::new(), CHANNELS);
    let (server, _clock) = start_server(config, data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let first = alice.send(place, Some("bonjour"), &[]).await.unwrap();
    let reply = edit_react_reply(&mut alice, &mut bob, &first).await;
    let search = ClientMessage::SearchMessages {
        scope: SearchScope::Channel { channel_id: place },
        query: SearchQuery::new("bob").unwrap(),
        before: None,
    };
    assert_eq!(ask(&mut bob, search).await, Ok(()));
    let found = bob
        .wait_for(|m| matches!(m, ServerMessage::SearchResults { .. }))
        .await;
    let ServerMessage::SearchResults { messages, .. } = found else {
        unreachable!()
    };
    let ids: Vec<MessageId> = messages.iter().map(|m| m.id).collect();
    assert_eq!(ids, [first.id]);
    let delete = ClientMessage::DeleteMessage {
        message_id: reply.id,
    };
    assert_eq!(ask(&mut bob, delete).await, Ok(()));
    server.shutdown().await;
}

/// F316: every participant pins, 50 at most per conversation.
#[tokio::test]
async fn every_participant_pins_fifty_at_most() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), CHANNELS), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let mut sent = Vec::new();
    for index in 0..=MAX_PINS_PER_CHANNEL {
        let text = format!("message {index}");
        sent.push(alice.send(place, Some(&text), &[]).await.unwrap().id);
    }
    for id in &sent[..MAX_PINS_PER_CHANNEL] {
        let pin = ClientMessage::PinMessage { message_id: *id };
        assert_eq!(ask(&mut bob, pin).await, Ok(()));
    }
    let last = ClientMessage::PinMessage {
        message_id: sent[MAX_PINS_PER_CHANNEL],
    };
    assert_eq!(ask(&mut alice, last).await, Err(ErrorCode::PinLimitReached));
    server.shutdown().await;
}

/// F316, F330: an admin who takes part has no more rights than a member:
/// they delete only their own messages, and `@tous` is plain text; a
/// mention of a non-participant is not kept.
#[tokio::test]
async fn an_admin_participant_is_a_participant_like_any_other() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let _carol = Session::open(server.local_addr(), &Client::new(), "carol").await;
    let place = direct_with(&mut root, alice.user_id).await;
    let hers = alice.send(place, Some("à moi"), &[]).await.unwrap();
    let delete = ClientMessage::DeleteMessage {
        message_id: hers.id,
    };
    assert_eq!(ask(&mut root, delete).await, Err(ErrorCode::Forbidden));
    let everyone = root.send(place, Some("@tous regardez"), &[]).await.unwrap();
    assert_eq!(everyone.mentions, MentionSet::none());
    let named = root
        .send(place, Some("@carol et @alice"), &[])
        .await
        .unwrap();
    let MentionSet::Users { users } = &named.mentions else {
        panic!("users expected: {:?}", named.mentions);
    };
    assert_eq!(users.as_slice(), [alice.user_id]);
    server.shutdown().await;
}

/// F317: files go in a direct message even when the channels refuse them;
/// they count in the quota of their author and in the total.
#[tokio::test]
async fn files_pass_whatever_the_channels_and_count_in_the_quotas() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let general = alice.channel("général");
    assert_eq!(
        alice.begin(general, file("refusé.bin", 10)).await,
        Err(ErrorCode::FilesNotAllowed)
    );
    let place = direct_with(&mut alice, bob.user_id).await;
    set_limits(&mut root, quotas(None, Some(100)))
        .await
        .unwrap();
    let upload = alice.upload(address, place, "privé.bin", &[7; 60]).await;
    let sent = alice.send(place, Some("tiens"), &[upload]).await.unwrap();
    assert_eq!(sent.content.attachments().len(), 1);
    assert_eq!(fetch(&mut root).await.unwrap().files_bytes, 60);
    assert!(alice.begin(place, file("b", 40)).await.is_ok());
    let over = alice.begin(place, file("c", 1)).await;
    assert_eq!(
        over,
        Err(ErrorCode::StorageQuotaReached {
            scope: QuotaScope::Member
        })
    );
    server.shutdown().await;
}

/// F249, F316: a GIF sent in a direct message never enters the library.
#[tokio::test]
async fn a_gif_of_a_direct_message_stays_out_of_the_library() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    post_gif(&mut alice, address, place, "privé.gif", &gif_bytes("p")).await;
    assert!(names(&mut admin).await.is_empty());
    server.shutdown().await;
}
