//! Read receipts against a real server (F328, F286 extended): published
//! live by `mark_read` and kept as `seen`, nothing for a `mark_read`
//! without effect; an invisible member out of voice reads without
//! publishing, and publishes on their return to a visible status, at their
//! next connection under a visible status, or on entering voice; a group
//! hidden by a participant brings them neither receipt nor update.

mod common;
mod direct_common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use direct_common::{
    direct_with, group_with, hide, list, listed, mark_read, receipts, received, rename, updates,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, Conversation, ErrorCode, MessageId, Status, UserId,
};
use files_common::Session;
use profile_common::{WITH_VOICE, join_voice, set_status};
use storage_common::start_server;

/// `seen` of `user` in `conversation`.
fn seen_of(conversation: &Conversation, user: UserId) -> Option<MessageId> {
    let participants = conversation.parts().participants.as_slice();
    participants
        .iter()
        .find(|p| p.user_id == user)
        .unwrap()
        .seen
}

/// F328: a reading reaches the other participants at once, in a group as
/// in a direct message, and stays as `seen`; a `mark_read` that does not
/// move the reading publishes nothing.
#[tokio::test]
async fn a_reading_is_published_live_and_kept() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let group = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let first = alice.send(group, Some("un"), &[]).await.unwrap().id;
    let second = alice.send(group, Some("deux"), &[]).await.unwrap().id;
    assert_eq!(mark_read(&mut bob, group, second).await, Ok(()));
    let receipt = (group, bob.user_id, second);
    for other in [&mut alice, &mut carol] {
        assert_eq!(receipts(&received(other).await), [receipt]);
    }
    assert!(receipts(&received(&mut bob).await).is_empty());
    let kept = listed(&mut carol, group).await.unwrap();
    assert_eq!(seen_of(&kept, bob.user_id), Some(second));
    assert_eq!(seen_of(&kept, carol.user_id), None);
    for again in [second, first] {
        assert_eq!(mark_read(&mut bob, group, again).await, Ok(()));
    }
    assert!(
        receipts(&received(&mut alice).await).is_empty(),
        "no effect"
    );
    let pair = direct_with(&mut alice, carol.user_id).await;
    let hello = alice.send(pair, Some("salut"), &[]).await.unwrap().id;
    assert_eq!(mark_read(&mut carol, pair, hello).await, Ok(()));
    assert_eq!(
        receipts(&received(&mut alice).await),
        [(pair, carol.user_id, hello)]
    );
    server.shutdown().await;
}

/// A message marks as read its own conversation only: one of another
/// conversation, shared or not, one of a channel or a deleted one is
/// `not_found`, and nothing is published nor kept.
#[tokio::test]
async fn a_message_from_elsewhere_marks_nothing() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let group = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let shared = direct_with(&mut alice, carol.user_id).await;
    let hidden = direct_with(&mut alice, bob.user_id).await;
    let general = carol.channel("général");
    let mut elsewhere = Vec::new();
    for place in [shared, hidden, general] {
        let sent = alice.send(place, Some("ailleurs"), &[]).await.unwrap();
        elsewhere.push(sent.id);
    }
    let deleted = alice.send(group, Some("trop tard"), &[]).await.unwrap().id;
    let request = ClientMessage::DeleteMessage {
        message_id: deleted,
    };
    assert_eq!(alice.ask(request).await.0, Ok(()));
    elsewhere.push(deleted);
    received(&mut alice).await;
    for message in elsewhere {
        let refused = mark_read(&mut carol, group, message).await;
        assert_eq!(refused, Err(ErrorCode::NotFound));
    }
    assert!(receipts(&received(&mut alice).await).is_empty());
    let kept = listed(&mut carol, group).await.unwrap();
    assert_eq!(seen_of(&kept, carol.user_id), None);
    server.shutdown().await;
}

/// A group of `alice` with an invisible `bob` and `carol`, and a message
/// of alice that bob reads while invisible; returns the group and the
/// message, after checking that nothing was published but bob's unread
/// moved.
async fn read_while_invisible(
    alice: &mut Session,
    bob: &mut Session,
    carol: UserId,
) -> (ChannelId, MessageId) {
    let group = group_with(alice, &[bob.user_id, carol]).await;
    let message = alice
        .send(group, Some("lu en secret"), &[])
        .await
        .unwrap()
        .id;
    assert_eq!(
        listed(bob, group).await.unwrap().parts().unread.count,
        2,
        "with the first message"
    );
    assert_eq!(mark_read(bob, group, message).await, Ok(()));
    assert_eq!(listed(bob, group).await.unwrap().parts().unread.count, 0);
    assert!(receipts(&received(alice).await).is_empty());
    let unseen = listed(alice, group).await.unwrap();
    assert_eq!(seen_of(&unseen, bob.user_id), None);
    (group, message)
}

/// F286 extended: an invisible member reads without publishing; back to a
/// visible status, their reading goes out.
#[tokio::test]
async fn an_invisible_reading_goes_out_on_a_visible_status() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let (group, message) = read_while_invisible(&mut alice, &mut bob, carol.user_id).await;
    assert_eq!(set_status(&mut bob, Status::Away).await.0, Ok(()));
    assert_eq!(
        receipts(&received(&mut alice).await),
        [(group, bob.user_id, message)]
    );
    let kept = listed(&mut alice, group).await.unwrap();
    assert_eq!(seen_of(&kept, bob.user_id), Some(message));
    server.shutdown().await;
}

/// F286 extended: read while invisible, published at the next connection
/// under a visible status, not under the invisible one.
#[tokio::test]
async fn an_invisible_reading_goes_out_at_a_visible_connection() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let bob_client = Client::new();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open_as(address, &bob_client, "bob", Status::Invisible).await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let (group, message) = read_while_invisible(&mut alice, &mut bob, carol.user_id).await;
    drop(bob);
    let mut still = Session::open_as(address, &bob_client, "bob", Status::Invisible).await;
    // The kept readings go out after `welcome`, before the first request.
    list(&mut still).await;
    assert!(receipts(&received(&mut alice).await).is_empty());
    drop(still);
    let mut bob = Session::open(address, &bob_client, "bob").await;
    list(&mut bob).await;
    assert_eq!(
        receipts(&received(&mut alice).await),
        [(group, bob.user_id, message)]
    );
    server.shutdown().await;
}

/// F286 extended: read while invisible, published on entering voice.
#[tokio::test]
async fn an_invisible_reading_goes_out_in_voice() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open_as(address, &Client::new(), "bob", Status::Invisible).await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let (group, message) = read_while_invisible(&mut alice, &mut bob, carol.user_id).await;
    assert_eq!(bob.ask(join_voice(&bob, "salon")).await.0, Ok(()));
    assert_eq!(
        receipts(&received(&mut alice).await),
        [(group, bob.user_id, message)]
    );
    server.shutdown().await;
}

/// F325: a participant who hid a group receives neither its receipts nor
/// its updates; the others do.
#[tokio::test]
async fn a_hidden_group_brings_neither_receipt_nor_update() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), WITH_VOICE), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let group = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let message = alice.send(group, Some("bonjour"), &[]).await.unwrap().id;
    hide(&mut carol, group).await.unwrap();
    assert_eq!(mark_read(&mut bob, group, message).await, Ok(()));
    let shown = received(&mut alice).await;
    assert_eq!(receipts(&shown), [(group, bob.user_id, message)]);
    assert_eq!(rename(&mut alice, group, Some("Discret")).await, Ok(()));
    assert_eq!(updates(&received(&mut bob).await).len(), 1);
    let hidden = received(&mut carol).await;
    assert!(receipts(&hidden).is_empty(), "{hidden:?}");
    assert!(updates(&hidden).is_empty(), "{hidden:?}");
    server.shutdown().await;
}
