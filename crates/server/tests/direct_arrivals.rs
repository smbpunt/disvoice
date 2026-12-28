//! What a member added to a group learns of the time before their arrival,
//! against a real server (F320, F324): a quoted old message is unavailable
//! everywhere, nothing live about an old message reaches them, their
//! unread at the connection start at their arrival, and the activity of
//! the group dates no message they cannot read.

mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use direct_common::{add, chat_events, group_with, listed, received};
use disvoice_protocol::{
    ChannelId, ChatMessage, ClientMessage, Emoji, History, HistoryAnchor, MessageBody, MessageId,
    OutgoingContent, Reply, SearchQuery, SearchScope, ServerMessage, UploadIds,
};
use files_common::Session;
use storage_common::start_server;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// Sends a reply to `target` in `channel_id`.
async fn reply(session: &mut Session, channel_id: ChannelId, target: MessageId, text: &str) {
    let body = Some(MessageBody::new(text).unwrap());
    let request = ClientMessage::SendMessage {
        channel_id,
        content: OutgoingContent::new(body, UploadIds::default()).unwrap(),
        reply_to: Some(target),
    };
    session.ask(request).await.0.unwrap();
}

/// The latest page of `channel_id`.
async fn latest(session: &mut Session, channel_id: ChannelId) -> Vec<ChatMessage> {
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

/// What a search of `text` in `channel_id` finds.
async fn found(session: &mut Session, channel_id: ChannelId, text: &str) -> Vec<ChatMessage> {
    let request = ClientMessage::SearchMessages {
        scope: SearchScope::Channel { channel_id },
        query: SearchQuery::new(text).unwrap(),
        before: None,
    };
    session.ask(request).await.0.unwrap();
    let answer = session
        .wait_for(|m| matches!(m, ServerMessage::SearchResults { .. }))
        .await;
    let ServerMessage::SearchResults { messages, .. } = answer else {
        unreachable!()
    };
    messages
}

/// F320: a reply to a message from before the arrival quotes it as
/// unavailable in the history, the search results and the last message of
/// the list; a participant from before sees it.
#[tokio::test]
async fn a_quote_from_before_is_unavailable_everywhere() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let mut dave = Session::open(address, &Client::new(), "dave").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let old = alice.send(place, Some("ancien"), &[]).await.unwrap();
    assert_eq!(add(&mut alice, place, dave.user_id).await, Ok(()));
    reply(&mut alice, place, old.id, "citation").await;
    let quotes = |messages: Vec<ChatMessage>| -> Vec<Option<Reply>> {
        messages.into_iter().map(|message| message.reply).collect()
    };
    assert_eq!(
        quotes(latest(&mut dave, place).await),
        [Some(Reply::Unavailable)]
    );
    let search = found(&mut dave, place, "citation").await;
    assert_eq!(quotes(search), [Some(Reply::Unavailable)]);
    let listed_by_dave = listed(&mut dave, place).await.unwrap();
    let last = listed_by_dave.parts().last_message.clone().unwrap();
    assert_eq!(last.reply, Some(Reply::Unavailable));
    let seen_by_bob = latest(&mut bob, place).await;
    let quoted: Vec<Option<Reply>> = quotes(seen_by_bob);
    assert!(
        quoted.iter().any(
            |q| matches!(q, Some(Reply::Available { message_id, .. }) if *message_id == old.id)
        ),
        "{quoted:?}"
    );
    server.shutdown().await;
}

/// F320: a pin or a reaction on a message from before the arrival reaches
/// the participants from before, not the added member.
#[tokio::test]
async fn nothing_live_about_an_old_message_reaches_the_added_member() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let mut dave = Session::open(address, &Client::new(), "dave").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let old = alice.send(place, Some("ancien"), &[]).await.unwrap();
    assert_eq!(add(&mut alice, place, dave.user_id).await, Ok(()));
    received(&mut dave).await;
    received(&mut bob).await;
    let pin = ClientMessage::PinMessage { message_id: old.id };
    assert_eq!(alice.ask(pin).await.0, Ok(()));
    let react = ClientMessage::AddReaction {
        message_id: old.id,
        emoji: Emoji::new("👍").unwrap(),
    };
    assert_eq!(alice.ask(react).await.0, Ok(()));
    let seen = received(&mut dave).await;
    assert!(chat_events(&seen).is_empty(), "{seen:?}");
    let heard = received(&mut bob).await;
    assert!(
        heard
            .iter()
            .any(|m| matches!(m, ServerMessage::MessagePinned { .. }))
    );
    assert!(
        heard
            .iter()
            .any(|m| matches!(m, ServerMessage::ReactionChanged { .. }))
    );
    server.shutdown().await;
}

/// F324: the unread of the `welcome` of an added member count the messages
/// since their arrival only.
#[tokio::test]
async fn the_unread_at_the_connection_start_at_the_arrival() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let dave_client = Client::new();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let dave = Session::open(address, &dave_client, "dave").await;
    let place = group_with(&mut alice, &[bob.user_id, dave.user_id]).await;
    let carol_client = Client::new();
    let carol = Session::open(address, &carol_client, "carol").await;
    for text in ["un", "deux", "trois"] {
        alice.send(place, Some(text), &[]).await.unwrap();
    }
    assert_eq!(add(&mut alice, place, carol.user_id).await, Ok(()));
    for text in ["quatre", "cinq"] {
        alice.send(place, Some(text), &[]).await.unwrap();
    }
    drop(carol);
    drop(dave);
    let carol = Session::open(address, &carol_client, "carol").await;
    let dave = Session::open(address, &dave_client, "dave").await;
    let count = |session: &Session| {
        let unread = session.server.unread.iter().find(|u| u.channel_id == place);
        unread.map(|u| u.count)
    };
    assert_eq!(count(&carol), Some(2), "from the arrival");
    assert_eq!(
        count(&dave),
        Some(6),
        "from the creation, first message included"
    );
    server.shutdown().await;
}

/// F320: the activity of a group seen by an added member is not older
/// than their arrival, so it dates no message they cannot read.
#[tokio::test]
async fn the_activity_dates_no_message_from_before() {
    let data = tempfile::tempdir().unwrap();
    let (server, clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let mut dave = Session::open(address, &Client::new(), "dave").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    clock.advance_seconds(60);
    alice.send(place, Some("ancien"), &[]).await.unwrap();
    let before = listed(&mut alice, place).await.unwrap().parts().activity_at;
    clock.advance_seconds(3_600);
    assert_eq!(add(&mut alice, place, dave.user_id).await, Ok(()));
    let seen = listed(&mut dave, place).await.unwrap();
    let arrival = seen
        .parts()
        .participants
        .as_slice()
        .iter()
        .find(|p| p.user_id == dave.user_id)
        .unwrap()
        .joined_at;
    assert_eq!(seen.parts().activity_at, arrival);
    assert!(seen.parts().activity_at.0 > before.0);
    server.shutdown().await;
}
