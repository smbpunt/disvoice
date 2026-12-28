//! What a participant of a group reads, against a real server (F320): from
//! their arrival only, by every request that reads (history at each
//! anchor, pins, search, quoted messages, unread, reactions, files and
//! thumbnails); nothing at all once removed or gone, broadcasts included;
//! added again, from their new arrival.

mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use direct_common::{
    add, chat_events, group_with, leave, listed, mark_read, received, remove, updates,
};
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, DirectEvent, Emoji, ErrorCode, FileId, History,
    HistoryAnchor, MessageBody, MessageId, OutgoingContent, Reply, SearchQuery, SearchScope,
    ServerMessage, UploadIds,
};
use files_common::{Session, get, image, put};
use storage_common::start_server;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// `seen` of `user` in `conversation`.
fn seen_of(
    conversation: &disvoice_protocol::Conversation,
    user: disvoice_protocol::UserId,
) -> Option<MessageId> {
    let participants = conversation.parts().participants.as_slice();
    participants
        .iter()
        .find(|p| p.user_id == user)
        .unwrap()
        .seen
}

/// A history page at `anchor`, or its refusal.
async fn page(
    session: &mut Session,
    channel_id: ChannelId,
    anchor: HistoryAnchor,
) -> Result<Vec<MessageId>, ErrorCode> {
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    session.ask(request).await.0?;
    let answer = session
        .wait_for(|m| matches!(m, ServerMessage::History(_)))
        .await;
    let ServerMessage::History(History { messages, .. }) = answer else {
        unreachable!()
    };
    Ok(messages.into_iter().map(|m| m.id).collect())
}

/// The pinned messages of `channel_id`, by their list and by a history page.
async fn pins(session: &mut Session, channel_id: ChannelId) -> Result<Vec<MessageId>, ErrorCode> {
    let request = ClientMessage::FetchPins {
        channel_id,
        before: None,
    };
    session.ask(request).await.0?;
    let answer = session
        .wait_for(|m| matches!(m, ServerMessage::Pins { .. }))
        .await;
    let ServerMessage::Pins { messages, .. } = answer else {
        unreachable!()
    };
    let listed: Vec<MessageId> = messages.into_iter().map(|m| m.id).collect();
    let anchor = HistoryAnchor::Latest;
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    session.ask(request).await.0?;
    let answer = session
        .wait_for(|m| matches!(m, ServerMessage::History(_)))
        .await;
    let ServerMessage::History(History { pins, .. }) = answer else {
        unreachable!()
    };
    assert_eq!(pins.as_slice(), listed, "a page names the same ones (F218)");
    Ok(listed)
}

/// What a search of `text` in `channel_id` finds.
async fn search(
    session: &mut Session,
    channel_id: ChannelId,
    text: &str,
) -> Result<Vec<MessageId>, ErrorCode> {
    let request = ClientMessage::SearchMessages {
        scope: SearchScope::Channel { channel_id },
        query: SearchQuery::new(text).unwrap(),
        before: None,
    };
    session.ask(request).await.0?;
    let answer = session
        .wait_for(|m| matches!(m, ServerMessage::SearchResults { .. }))
        .await;
    let ServerMessage::SearchResults { messages, .. } = answer else {
        unreachable!()
    };
    Ok(messages.into_iter().map(|m| m.id).collect())
}

/// A reply to `target` in `channel`.
fn reply(channel_id: ChannelId, target: MessageId, text: &str) -> ClientMessage {
    let body = Some(MessageBody::new(text).unwrap());
    ClientMessage::SendMessage {
        channel_id,
        content: OutgoingContent::new(body, UploadIds::default()).unwrap(),
        reply_to: Some(target),
    }
}

/// Requests that name message `id` of `place`.
fn on_message(place: ChannelId, id: MessageId) -> Vec<ClientMessage> {
    let emoji = || Emoji::new("👍").unwrap();
    vec![
        reply(place, id, "je cite"),
        ClientMessage::FetchHistory {
            channel_id: place,
            anchor: HistoryAnchor::Around { message_id: id },
        },
        ClientMessage::MarkRead {
            channel_id: place,
            message_id: id,
        },
        ClientMessage::AddReaction {
            message_id: id,
            emoji: emoji(),
        },
        ClientMessage::FetchReactors {
            message_id: id,
            emoji: emoji(),
        },
        ClientMessage::PinMessage { message_id: id },
    ]
}

async fn answers(
    session: &mut Session,
    requests: Vec<ClientMessage>,
) -> Vec<Result<(), ErrorCode>> {
    let mut answers = Vec::new();
    for request in requests {
        answers.push(session.ask(request).await.0);
    }
    answers
}

/// Posts an image with its thumbnail and `text`; returns the message and
/// its file.
async fn post_image(
    session: &mut Session,
    server: std::net::SocketAddr,
    place: ChannelId,
    text: &str,
) -> (ChatMessage, FileId) {
    let upload = session
        .begin(place, image("photo.png", 6, 3))
        .await
        .unwrap();
    for (part, bytes) in [("", b"pixels".as_slice()), ("/thumbnail", b"min")] {
        let path = format!("/uploads/{upload}{part}");
        assert_eq!(
            put(server, Some(&session.token), &path, bytes).await.status,
            204
        );
    }
    let message = session.send(place, Some(text), &[upload]).await.unwrap();
    let file = message.content.attachments()[0].id;
    (message, file)
}

/// Statuses of a file and its thumbnail for `session`.
async fn file_statuses(server: std::net::SocketAddr, session: &Session, file: FileId) -> [u16; 2] {
    let mut statuses = [0; 2];
    for (status, part) in statuses.iter_mut().zip(["", "/thumbnail"]) {
        let path = format!("/files/{file}{part}");
        *status = get(server, Some(&session.token), &path).await.status;
    }
    statuses
}

/// What `dave`, added between messages `old` and `new` (each with its
/// file), reads: from `new` on only, by every request.
async fn reads_nothing_before(
    dave: &mut Session,
    address: std::net::SocketAddr,
    place: ChannelId,
    old: (MessageId, FileId),
    new: (MessageId, FileId),
) {
    let quoting = page(dave, place, HistoryAnchor::Latest).await.unwrap();
    assert_eq!(quoting.len(), 2);
    assert!(!quoting.contains(&old.0));
    let before_new = HistoryAnchor::Before { message_id: new.0 };
    let earlier = page(dave, place, before_new).await.unwrap();
    assert_eq!(earlier.len(), 1, "only the reply: {earlier:?}");
    let after_old = HistoryAnchor::After { message_id: old.0 };
    assert_eq!(page(dave, place, after_old).await.unwrap().len(), 2);
    assert_eq!(pins(dave, place).await, Ok(vec![]));
    assert_eq!(search(dave, place, "ancien").await, Ok(vec![]));
    assert_eq!(search(dave, place, "nouvelle").await, Ok(vec![new.0]));
    let unknown = MessageId::new(9_999).unwrap();
    let expected = answers(dave, on_message(place, unknown)).await;
    assert!(
        expected.iter().all(|a| *a == Err(ErrorCode::NotFound)),
        "{expected:?}"
    );
    assert_eq!(answers(dave, on_message(place, old.0)).await, expected);
    assert_eq!(file_statuses(address, dave, old.1).await, [404, 404]);
    assert_eq!(file_statuses(address, dave, new.1).await, [200, 200]);
    assert_eq!(listed(dave, place).await.unwrap().parts().unread.count, 2);
}

/// F320: a member added to a group reads nothing from before their
/// arrival, by any request: each answers like an unknown message, their
/// files are 404, a quoted old message is unavailable, and nothing about
/// an old message reaches them.
#[tokio::test]
async fn an_added_member_reads_nothing_from_before() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let mut dave = Session::open(address, &Client::new(), "dave").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let (old, old_file) = post_image(&mut alice, address, place, "ancien secret").await;
    assert_eq!(
        alice
            .ask(ClientMessage::PinMessage { message_id: old.id })
            .await
            .0,
        Ok(())
    );
    assert_eq!(mark_read(&mut bob, place, old.id).await, Ok(()));
    assert_eq!(add(&mut alice, place, dave.user_id).await, Ok(()));
    let opened = listed(&mut dave, place).await.unwrap();
    assert_eq!(opened.parts().last_message, None);
    assert_eq!(
        seen_of(&opened, bob.user_id),
        None,
        "a reading under the floor"
    );
    let joined = updates(&received(&mut bob).await).pop().unwrap();
    let bob_seen = joined
        .participants
        .as_slice()
        .iter()
        .find(|p| p.user_id == bob.user_id);
    assert_eq!(
        bob_seen.unwrap().seen,
        Some(old.id),
        "above the floor of bob"
    );
    assert_eq!(opened.parts().unread.count, 0);
    assert_eq!(
        page(&mut dave, place, HistoryAnchor::Latest).await,
        Ok(vec![])
    );
    alice
        .ask(reply(place, old.id, "nouveau message"))
        .await
        .0
        .unwrap();
    let (new, new_file) = post_image(&mut alice, address, place, "nouvelle photo").await;
    let old = (old.id, old_file);
    reads_nothing_before(&mut dave, address, place, old, (new.id, new_file)).await;
    // The reply quotes a message from before: unavailable to dave, in the
    // history and live.
    alice
        .edit(old.0, Some("ancien modifié"), &[])
        .await
        .unwrap();
    alice.ask(reply(place, old.0, "encore")).await.0.unwrap();
    let seen = received(&mut dave).await;
    let quotes: Vec<&Reply> = seen
        .iter()
        .filter_map(|m| match m {
            ServerMessage::MessageCreated { message } => message.reply.as_ref(),
            ServerMessage::MessageEdited { message } => {
                assert_ne!(message.id, old.0, "no edit of an old message");
                None
            }
            _ => None,
        })
        .collect();
    assert_eq!(quotes, [&Reply::Unavailable]);
    server.shutdown().await;
}

/// F320: a removed member and a member who left get the answers of an
/// unknown place, their files answer 404, and nothing of the group reaches
/// them any more.
#[tokio::test]
async fn a_member_removed_or_gone_reads_and_hears_nothing() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id, dave.user_id]).await;
    let (message, file) = post_image(&mut alice, address, place, "pour tous").await;
    assert_eq!(remove(&mut alice, place, carol.user_id).await, Ok(()));
    assert_eq!(leave(&mut bob, place).await, Ok(()));
    let unknown = ChannelId::new(9_999).unwrap();
    for gone in [&mut carol, &mut bob] {
        let seen = received(gone).await;
        assert!(
            seen.contains(&ServerMessage::Direct(DirectEvent::ConversationClosed {
                channel_id: place
            }))
        );
        assert!(listed(gone, place).await.is_none());
        assert_eq!(
            page(gone, place, HistoryAnchor::Latest).await,
            Err(ErrorCode::NotFound)
        );
        assert_eq!(pins(gone, place).await, Err(ErrorCode::NotFound));
        assert_eq!(search(gone, place, "tous").await, Err(ErrorCode::NotFound));
        let expected = answers(gone, on_message(unknown, MessageId::new(9_999).unwrap())).await;
        assert_eq!(answers(gone, on_message(place, message.id)).await, expected);
        assert_eq!(file_statuses(address, gone, file).await, [404, 404]);
    }
    alice.send(place, Some("après"), &[]).await.unwrap();
    alice.edit(message.id, Some("modifié"), &[]).await.unwrap();
    assert_eq!(mark_read(&mut alice, place, message.id).await, Ok(()));
    for gone in [&mut carol, &mut bob] {
        let seen = received(gone).await;
        assert!(chat_events(&seen).is_empty(), "{seen:?}");
    }
    server.shutdown().await;
}

/// F320, M19: removed then added again, a member reads from their new
/// arrival, not from their first one.
#[tokio::test]
async fn a_member_added_again_reads_from_the_new_arrival() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let first = alice.send(place, Some("un"), &[]).await.unwrap();
    assert_eq!(mark_read(&mut carol, place, first.id).await, Ok(()));
    assert_eq!(remove(&mut alice, place, carol.user_id).await, Ok(()));
    let second = alice.send(place, Some("deux"), &[]).await.unwrap();
    assert_eq!(add(&mut alice, place, carol.user_id).await, Ok(()));
    let third = alice.send(place, Some("trois"), &[]).await.unwrap();
    assert_eq!(
        page(&mut carol, place, HistoryAnchor::Latest).await,
        Ok(vec![third.id])
    );
    let again = listed(&mut carol, place).await.unwrap();
    assert_eq!(again.parts().unread.count, 1);
    let me = again
        .parts()
        .participants
        .as_slice()
        .iter()
        .find(|p| p.user_id == carol.user_id)
        .unwrap()
        .seen;
    assert_eq!(me, None, "the old reading is gone");
    assert_eq!(
        answers(&mut carol, on_message(place, second.id)).await,
        answers(
            &mut carol,
            on_message(place, MessageId::new(9_999).unwrap())
        )
        .await
    );
    server.shutdown().await;
}
