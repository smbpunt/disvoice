//! Nothing of a direct message leaks, against a real server (F330): no
//! event reaches a third member or an admin who take no part, whatever
//! happens there; its messages are unknown to the requests of a channel;
//! the cleanup of old files leaves its files; a conversation that takes the
//! identifier of a deleted channel reaches none of its old readers, nor
//! does its purge.

mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use direct_common::{chat_events, direct_with, received};
use disvoice_protocol::{
    ChannelId, ChannelName, ChannelType, CleanupAction, CleanupTarget, ClientMessage, Days, Emoji,
    ErrorCode, HistoryAnchor, MessageBody, MessageId, OutgoingContent, ServerMessage, UploadIds,
};
use files_common::{Session, get};
use storage_common::{DAY, apply, history, plan, start_server};

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

async fn ask(session: &mut Session, request: ClientMessage) -> Result<(), ErrorCode> {
    session.ask(request).await.0
}

/// Everything that can happen to a message of `place`, written by `alice`
/// and answered by `bob`: creation (and `conversation_opened`), edit,
/// reaction, pin, unpin, deletion.
async fn whole_life(alice: &mut Session, bob: &mut Session, place: ChannelId) {
    let message = alice.send(place, Some("privé"), &[]).await.unwrap();
    alice
        .edit(message.id, Some("très privé"), &[])
        .await
        .unwrap();
    let emoji = Emoji::new("👍").unwrap();
    let id = message.id;
    let requests = [
        ClientMessage::AddReaction {
            message_id: id,
            emoji,
        },
        ClientMessage::PinMessage { message_id: id },
        ClientMessage::UnpinMessage { message_id: id },
    ];
    for request in requests {
        assert_eq!(ask(bob, request).await, Ok(()));
    }
    let delete = ClientMessage::DeleteMessage { message_id: id };
    assert_eq!(ask(alice, delete).await, Ok(()));
}

/// Reply to `reply_to` in `channel`.
fn reply_in(channel: ChannelId, reply_to: MessageId) -> ClientMessage {
    let body = Some(MessageBody::new("je cite").unwrap());
    ClientMessage::SendMessage {
        channel_id: channel,
        content: OutgoingContent::new(body, UploadIds::default()).unwrap(),
        reply_to: Some(reply_to),
    }
}

/// Requests of channel `channel` that name message `id` of somewhere else
/// (pinning names no channel: `direct_rights` covers it for strangers).
fn channel_requests_on(channel: ChannelId, id: MessageId) -> Vec<ClientMessage> {
    vec![
        reply_in(channel, id),
        ClientMessage::FetchHistory {
            channel_id: channel,
            anchor: HistoryAnchor::Around { message_id: id },
        },
        ClientMessage::MarkRead {
            channel_id: channel,
            message_id: id,
        },
    ]
}

/// F330: a third member and an admin, silent all along, received nothing of
/// the conversation: not even `conversation_opened`.
#[tokio::test]
async fn strangers_receive_nothing_of_a_conversation() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let mut root = Session::open(address, &admin, "root").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    whole_life(&mut alice, &mut bob, place).await;
    let seen = received(&mut bob).await;
    assert!(
        seen.iter()
            .any(|m| matches!(m, ServerMessage::MessageDeleted { .. })),
        "the participant hears it all: {seen:?}"
    );
    for stranger in [&mut carol, &mut root] {
        let seen = received(stranger).await;
        assert!(chat_events(&seen).is_empty(), "{seen:?}");
    }
    server.shutdown().await;
}

/// F330: a message of a conversation is unknown to the requests of a
/// channel, for a third member as for a participant who would quote it
/// there; the answers are those of an unknown message and nothing is
/// created.
#[tokio::test]
async fn a_private_message_is_unknown_in_a_channel() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let general = alice.channel("général");
    let place = direct_with(&mut alice, bob.user_id).await;
    let private = alice.send(place, Some("privé"), &[]).await.unwrap().id;
    let unknown = MessageId::new(9_999).unwrap();
    for session in [&mut carol, &mut alice] {
        for (request, control) in channel_requests_on(general, private)
            .into_iter()
            .zip(channel_requests_on(general, unknown))
        {
            let got = ask(session, request.clone()).await;
            assert_eq!(got, ask(session, control).await, "{request:?}");
            assert_eq!(got, Err(ErrorCode::NotFound), "{request:?}");
        }
    }
    assert!(history(&mut carol, general).await.is_empty());
    server.shutdown().await;
}

/// F330, F329: the cleanup of old files leaves those of the conversations:
/// neither counted in the plan nor removed, and nobody hears of them.
#[tokio::test]
async fn old_files_of_conversations_survive_the_cleanup() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let mut root = Session::open(address, &admin, "root").await;
    let general = root.channel("général");
    let place = direct_with(&mut alice, bob.user_id).await;
    let upload = alice.upload(address, place, "vieux.bin", &[1; 40]).await;
    let private = alice.send(place, Some("vieux"), &[upload]).await.unwrap();
    let public = root.upload(address, general, "public.bin", &[2; 10]).await;
    root.send(general, Some("public"), &[public]).await.unwrap();
    clock.advance_seconds(30 * DAY);
    let days = Days::new(7).unwrap();
    let count = plan(&mut root, CleanupTarget::FilesOlderThan { days }).await;
    assert_eq!(count.map(|c| (c.files, c.bytes)), Ok((1, 10)));
    let done = apply(&mut root, CleanupAction::FilesOlderThan { days }).await;
    assert_eq!(done.map(|c| c.files), Ok(1));
    let file = private.content.attachments()[0].id;
    let path = format!("/files/{file}");
    assert_eq!(get(address, Some(&bob.token), &path).await.status, 200);
    assert_eq!(history(&mut bob, place).await.len(), 1);
    let seen = received(&mut carol).await;
    assert!(chat_events(&seen).iter().all(|m| !mentions_place(m, place)));
    server.shutdown().await;
}

/// Does this event name `place`?
fn mentions_place(message: &ServerMessage, place: ChannelId) -> bool {
    let text = serde_json::to_string(message).unwrap();
    text.contains(&format!("\"channel_id\":{place}"))
}

/// Creates then deletes a channel, seen by `carol`, and opens a direct
/// message between `alice` and `bob`, which takes its identifier.
async fn reused_place(
    root: &mut Session,
    alice: &mut Session,
    bob: &Session,
    carol: &mut Session,
) -> ChannelId {
    let create = ClientMessage::CreateChannel {
        category_id: None,
        name: ChannelName::new("éphémère").unwrap(),
        channel_type: ChannelType::Text,
    };
    assert_eq!(ask(root, create).await, Ok(()));
    let created = carol
        .wait_for(|m| matches!(m, ServerMessage::LayoutChanged { .. }))
        .await;
    let ServerMessage::LayoutChanged { channels, .. } = created else {
        unreachable!()
    };
    let old = channels
        .iter()
        .find(|c| c.name.as_str() == "éphémère")
        .unwrap()
        .id;
    let delete = ClientMessage::DeleteChannel { channel_id: old };
    assert_eq!(ask(root, delete).await, Ok(()));
    let place = direct_with(alice, bob.user_id).await;
    assert_eq!(place, old, "the identifier is taken again");
    place
}

/// F330: a conversation that takes the identifier of a deleted channel
/// reaches none of the readers of that channel.
#[tokio::test]
async fn a_conversation_on_a_reused_channel_id_reaches_no_old_reader() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let place = reused_place(&mut root, &mut alice, &bob, &mut carol).await;
    whole_life(&mut alice, &mut bob, place).await;
    for reader in [&mut carol, &mut root] {
        let seen = received(reader).await;
        assert!(chat_events(&seen).is_empty(), "{seen:?}");
    }
    server.shutdown().await;
}

/// F330, F370: the purge of the direct messages of a conversation that
/// took the identifier of a deleted channel reaches neither the old reader
/// of that channel nor the admin who runs it: bob, participant, learns
/// it; both receive a message of the channel alice sends after.
#[tokio::test]
async fn a_purge_on_a_reused_channel_id_reaches_no_old_reader() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let place = reused_place(&mut root, &mut alice, &bob, &mut carol).await;
    for text in ["un", "deux"] {
        alice.send(place, Some(text), &[]).await.unwrap();
    }
    received(&mut carol).await;
    received(&mut root).await;
    clock.advance_seconds(10 * DAY);
    let days = Days::new(7).unwrap();
    let purge = CleanupAction::DirectMessagesOlderThan { days };
    assert_eq!(apply(&mut root, purge).await.unwrap().messages, 2);
    let reset = |m: &ServerMessage| matches!(m, ServerMessage::HistoryReset { channel_id } if *channel_id == place);
    bob.wait_for(reset).await;
    let general = root.channel("général");
    let witness = alice.send(general, Some("témoin"), &[]).await.unwrap();
    for reader in [&mut carol, &mut root] {
        let seen = received(reader).await;
        let witnessed = |m: &&ServerMessage| matches!(m, ServerMessage::MessageCreated { message } if message.id == witness.id);
        assert!(seen.iter().any(|m| witnessed(&m)), "{seen:?}");
        let leaks: Vec<_> = seen.iter().filter(|m| mentions_place(m, place)).collect();
        assert!(leaks.is_empty(), "{leaks:?}");
    }
    server.shutdown().await;
}
