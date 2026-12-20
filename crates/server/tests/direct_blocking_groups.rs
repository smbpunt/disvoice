//! A blocked member in a shared group (T124, F336, F337), against a real
//! server: their messages arrive but count for nothing in my unread, even
//! when they mention me or reply to me, and do not bring back a group I
//! hid; neither sees the reading nor the "typing" of the other, also after
//! a reconnection.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use blocking_common::{GENERAL, block};
use common::{Client, config};
use direct_common::{group_with, hide, listed, mark_read, receipts, received, typing, typings};
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, Conversation, MessageBody, MessageId, OutgoingContent,
    ServerMessage, UploadIds, UserId,
};
use files_common::Session;
use storage_common::start_server;

/// `send_message` of `text` in `channel`, replying to `reply_to`.
async fn reply(
    session: &mut Session,
    channel: ChannelId,
    text: &str,
    reply_to: MessageId,
) -> ChatMessage {
    let body = MessageBody::new(text).unwrap();
    let content = OutgoingContent::new(Some(body), UploadIds::default()).unwrap();
    let request = ClientMessage::SendMessage {
        channel_id: channel,
        content,
        reply_to: Some(reply_to),
    };
    assert_eq!(session.ask(request).await.0, Ok(()));
    let created = session
        .wait_for(|m| matches!(m, ServerMessage::MessageCreated { .. }))
        .await;
    let ServerMessage::MessageCreated { message } = created else {
        unreachable!()
    };
    message
}

/// `seen` of `user` in `conversation`.
fn seen_of(conversation: &Conversation, user: UserId) -> Option<MessageId> {
    let participants = conversation.parts().participants.as_slice();
    participants
        .iter()
        .find(|p| p.user_id == user)
        .unwrap()
        .seen
}

/// Ids of the messages created among `messages`.
fn created(messages: &[ServerMessage]) -> Vec<MessageId> {
    messages
        .iter()
        .filter_map(|m| match m {
            ServerMessage::MessageCreated { message } => Some(message.id),
            _ => None,
        })
        .collect()
}

/// F337: in a group shared with a member I blocked, their messages reach
/// me, but my unread does not rise, neither in the list nor at the next
/// connection, even when they mention me or reply to me.
#[tokio::test]
async fn the_messages_of_a_blocked_member_arrive_but_count_for_nothing() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let alice_client = Client::new();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let group = group_with(&mut carol, &[alice.user_id, bob.user_id]).await;
    let mine = alice.send(group, Some("coucou"), &[]).await.unwrap().id;
    assert_eq!(
        direct_common::mark_read(&mut alice, group, mine).await,
        Ok(())
    );
    received(&mut alice).await;
    assert_eq!(block(&mut alice, bob.user_id).await, Ok(()));
    let mention = bob
        .send(group, Some("@alice tu es là ?"), &[])
        .await
        .unwrap();
    let answer = reply(&mut bob, group, "je te réponds", mine).await;
    let seen = received(&mut alice).await;
    assert_eq!(created(&seen), [mention.id, answer.id]);
    let unread = listed(&mut alice, group).await.unwrap().parts().unread;
    assert_eq!((unread.count, unread.mentions, unread.replies), (0, 0, 0));
    drop(alice);
    let alice = Session::open(address, &alice_client, "alice").await;
    let counted = alice.server.unread.iter().find(|u| u.channel_id == group);
    assert!(counted.is_none(), "{counted:?}");
    carol.send(group, Some("et moi ?"), &[]).await.unwrap();
    let mut alice = alice;
    let unread = listed(&mut alice, group).await.unwrap().parts().unread;
    assert_eq!(unread.count, 1, "the others still count");
    server.shutdown().await;
}

/// F337: a group I hid does not come back for a message of a member I
/// blocked; it does for the message of another.
#[tokio::test]
async fn a_blocked_member_does_not_bring_back_a_hidden_group() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let group = group_with(&mut carol, &[alice.user_id, bob.user_id]).await;
    assert_eq!(block(&mut alice, bob.user_id).await, Ok(()));
    assert_eq!(hide(&mut alice, group).await, Ok(()));
    bob.send(group, Some("@alice reviens"), &[]).await.unwrap();
    let seen = received(&mut alice).await;
    assert!(created(&seen).is_empty(), "{seen:?}");
    assert!(listed(&mut alice, group).await.is_none());
    let back = carol.send(group, Some("reviens"), &[]).await.unwrap();
    let opened = alice
        .wait_for(|m| matches!(m, ServerMessage::MessageCreated { .. }))
        .await;
    assert_eq!(opened, ServerMessage::MessageCreated { message: back });
    assert!(listed(&mut alice, group).await.is_some());
    server.shutdown().await;
}

/// F336: between a blocker and the blocked, either way, neither the
/// "typing" nor the reading passes, live or as `seen` after a
/// reconnection; the third participant sees both.
#[tokio::test]
async fn readings_and_typing_stop_between_blocked_members() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) = start_server(config(GENERAL), data.path()).await;
    let address = server.local_addr();
    let alice_client = Client::new();
    let bob_client = Client::new();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let group = group_with(&mut carol, &[alice.user_id, bob.user_id]).await;
    let message = carol.send(group, Some("lu ?"), &[]).await.unwrap().id;
    assert_eq!(block(&mut alice, bob.user_id).await, Ok(()));
    assert_eq!(mark_read(&mut alice, group, message).await, Ok(()));
    assert_eq!(mark_read(&mut bob, group, message).await, Ok(()));
    assert_eq!(typing(&mut alice, group).await, Ok(()));
    assert_eq!(typing(&mut bob, group).await, Ok(()));
    let (alice_id, bob_id) = (alice.user_id, bob.user_id);
    for (session, other) in [(&mut alice, bob_id), (&mut bob, alice_id)] {
        let seen = received(session).await;
        assert!(receipts(&seen).iter().all(|r| r.1 != other), "{seen:?}");
        assert!(typings(&seen).iter().all(|t| t.1 != other), "{seen:?}");
    }
    let seen = received(&mut carol).await;
    assert_eq!(receipts(&seen).len(), 2);
    assert_eq!(typings(&seen).len(), 2);
    drop((alice, bob));
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let mine = listed(&mut alice, group).await.unwrap();
    assert_eq!(seen_of(&mine, bob.user_id), None);
    let theirs = listed(&mut bob, group).await.unwrap();
    assert_eq!(seen_of(&theirs, alice.user_id), None);
    let thirds = listed(&mut carol, group).await.unwrap();
    assert_eq!(seen_of(&thirds, alice.user_id), Some(message));
    assert_eq!(seen_of(&thirds, bob.user_id), Some(message));
    server.shutdown().await;
}
