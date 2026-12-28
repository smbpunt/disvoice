//! Direct messages against a real server (F315, F322 to F325, F329):
//! one conversation per pair, never with oneself, nothing for the other
//! member before the first message, unread at the connection, hidden
//! conversations, the list by activity, everything kept across a restart.

mod common;
mod direct_common;
mod files_common;
mod raw_common;

use common::{Client, config_with_admin, start_server};
use direct_common::{chat_events, direct_with, hide, list, list_after, open_direct, places};
use disvoice_protocol::{
    ClientMessage, ConversationCursor, ConversationKind, DirectEvent, Emoji, ErrorCode, History,
    HistoryState, MessageBody, ServerMessage, UserId,
};
use files_common::Session;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// F315, F322: opening twice, from either side, gives the same direct
/// message; nobody writes to themselves; an unknown member is unknown.
#[tokio::test]
async fn one_direct_message_per_pair_and_none_with_oneself() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let opened = open_direct(&mut alice, bob.user_id).await.unwrap();
    let parts = opened.parts();
    assert_eq!(parts.kind, ConversationKind::Direct);
    let members: Vec<UserId> = parts
        .participants
        .as_slice()
        .iter()
        .map(|p| p.user_id)
        .collect();
    assert_eq!(members.len(), 2);
    assert!(members.contains(&alice.user_id) && members.contains(&bob.user_id));
    assert_eq!(parts.last_message, None);
    assert_eq!(direct_with(&mut alice, bob.user_id).await, parts.channel_id);
    assert_eq!(direct_with(&mut bob, alice.user_id).await, parts.channel_id);
    let me = alice.user_id;
    let alone = open_direct(&mut alice, me).await;
    assert_eq!(alone.unwrap_err(), ErrorCode::InvalidState);
    let unknown = open_direct(&mut alice, UserId::new(999).unwrap()).await;
    assert_eq!(unknown.unwrap_err(), ErrorCode::NotFound);
    server.shutdown().await;
}

/// F322: a new direct message reaches the other member only with its first
/// message: `conversation_opened`, then `message_created`.
#[tokio::test]
async fn the_other_member_sees_nothing_before_the_first_message() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    assert_eq!(places(&list(&mut alice).await.conversations), [place]);
    let listed = list(&mut bob).await;
    assert!(listed.conversations.is_empty());
    assert!(
        chat_events(&listed.before).is_empty(),
        "{:?}",
        listed.before
    );
    alice.send(place, Some("salut"), &[]).await.unwrap();
    let listed = list(&mut bob).await;
    let events = chat_events(&listed.before);
    assert_eq!(events.len(), 2, "{events:?}");
    let ServerMessage::Direct(DirectEvent::ConversationOpened { conversation }) = events[0] else {
        panic!("conversation_opened first: {events:?}");
    };
    assert_eq!(conversation.parts().channel_id, place);
    assert_eq!(conversation.parts().unread.count, 1);
    assert!(
        matches!(events[1], ServerMessage::MessageCreated { message } if message.channel_id == place)
    );
    assert_eq!(places(&listed.conversations), [place]);
    let last = listed.conversations[0]
        .parts()
        .last_message
        .as_ref()
        .unwrap();
    assert_eq!(
        last.content
            .as_text()
            .unwrap()
            .body()
            .map(MessageBody::as_str),
        Some("salut")
    );
    server.shutdown().await;
}

/// F316, F324: an offline member finds the messages and their unread at
/// their next connection.
#[tokio::test]
async fn an_offline_member_finds_messages_and_unread_at_login() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let bob_client = Client::new();
    let bob_id = Session::open(server.local_addr(), &bob_client, "bob")
        .await
        .user_id;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let place = direct_with(&mut alice, bob_id).await;
    alice.send(place, Some("un"), &[]).await.unwrap();
    alice.send(place, Some("deux"), &[]).await.unwrap();
    let mut bob = Session::open(server.local_addr(), &bob_client, "bob").await;
    let unread = bob.server.unread.iter().find(|u| u.channel_id == place);
    assert_eq!(unread.map(|u| u.count), Some(2), "{:?}", bob.server.unread);
    let listed = list(&mut bob).await;
    assert_eq!(places(&listed.conversations), [place]);
    let request = ClientMessage::FetchHistory {
        channel_id: place,
        anchor: disvoice_protocol::HistoryAnchor::Latest,
    };
    bob.ask(request).await.0.unwrap();
    let page = bob
        .wait_for(|m| matches!(m, ServerMessage::History(_)))
        .await;
    let ServerMessage::History(History { messages, .. }) = page else {
        unreachable!()
    };
    let texts: Vec<&str> = messages
        .iter()
        .filter_map(|m| m.content.as_text().unwrap().body().map(MessageBody::as_str))
        .collect();
    assert_eq!(texts, ["deux", "un"], "newest first");
    server.shutdown().await;
}

/// F325: a hidden conversation receives no event (edit, reaction, pin),
/// stays hidden after a reconnection, and comes back at the next message
/// and at `open_direct`.
#[tokio::test]
async fn a_hidden_conversation_stays_silent_until_it_reappears() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let bob_client = Client::new();
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &bob_client, "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let first = alice.send(place, Some("premier"), &[]).await.unwrap();
    hide(&mut bob, place).await.unwrap();
    assert!(list(&mut bob).await.conversations.is_empty());
    alice.edit(first.id, Some("modifié"), &[]).await.unwrap();
    let emoji = Emoji::new("👍").unwrap();
    let reaction = ClientMessage::AddReaction {
        message_id: first.id,
        emoji,
    };
    alice.ask(reaction).await.0.unwrap();
    let pin = ClientMessage::PinMessage {
        message_id: first.id,
    };
    alice.ask(pin).await.0.unwrap();
    let listed = list(&mut bob).await;
    assert!(
        chat_events(&listed.before).is_empty(),
        "{:?}",
        listed.before
    );
    drop(bob);
    let mut bob = Session::open(server.local_addr(), &bob_client, "bob").await;
    assert!(list(&mut bob).await.conversations.is_empty());
    assert!(!bob.server.unread.iter().any(|u| u.channel_id == place));
    alice.send(place, Some("revoilà"), &[]).await.unwrap();
    let listed = list(&mut bob).await;
    assert!(matches!(
        chat_events(&listed.before)[..],
        [
            ServerMessage::Direct(DirectEvent::ConversationOpened { .. }),
            ServerMessage::MessageCreated { .. }
        ]
    ));
    assert_eq!(places(&listed.conversations), [place]);
    hide(&mut bob, place).await.unwrap();
    assert_eq!(direct_with(&mut bob, alice.user_id).await, place);
    assert_eq!(places(&list(&mut bob).await.conversations), [place]);
    // Its own author's message shows it again too: the first message that
    // arrives there.
    hide(&mut alice, place).await.unwrap();
    alice.send(place, Some("encore"), &[]).await.unwrap();
    assert_eq!(places(&list(&mut alice).await.conversations), [place]);
    server.shutdown().await;
}

/// F330: hiding a conversation one does not take part in answers like an
/// unknown place.
#[tokio::test]
async fn hiding_a_foreign_conversation_is_unknown() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    assert_eq!(hide(&mut root, place).await, Err(ErrorCode::NotFound));
    let general = root.channel("général");
    assert_eq!(hide(&mut root, general).await, Err(ErrorCode::NotFound));
    server.shutdown().await;
}

/// F323: the list goes by last message, 50 per page, then the rest after
/// the cursor of the last one.
#[tokio::test]
async fn the_list_goes_by_last_message_fifty_per_page() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut opened = Vec::new();
    for index in 0..51 {
        let name = format!("membre{index}");
        let other = Session::open(server.local_addr(), &Client::new(), &name).await;
        opened.push(direct_with(&mut alice, other.user_id).await);
    }
    alice
        .send(opened[0], Some("tout en haut"), &[])
        .await
        .unwrap();
    let first = list(&mut alice).await;
    assert_eq!(first.conversations.len(), 50);
    assert_eq!(first.state, HistoryState::More);
    assert_eq!(places(&first.conversations)[0], opened[0]);
    let activity: Vec<_> = first
        .conversations
        .iter()
        .map(|c| (c.parts().activity_at, c.parts().channel_id))
        .collect();
    assert!(
        activity.windows(2).all(|pair| pair[0] > pair[1]),
        "{activity:?}"
    );
    let last = first.conversations.last().unwrap().parts();
    let cursor = ConversationCursor {
        activity_at: last.activity_at,
        channel_id: last.channel_id,
    };
    let rest = list_after(&mut alice, Some(cursor)).await;
    assert_eq!(rest.conversations.len(), 1);
    assert_eq!(rest.state, HistoryState::Complete);
    let mut all = places(&first.conversations);
    all.extend(places(&rest.conversations));
    all.sort();
    opened.sort();
    assert_eq!(all, opened);
    server.shutdown().await;
}

/// F329: after a restart, the conversation, its messages, its list and
/// what was hidden are all still there.
#[tokio::test]
async fn everything_is_kept_across_a_restart() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (alice_client, bob_client) = (Client::new(), Client::new());
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &alice_client, "alice").await;
    let mut bob = Session::open(server.local_addr(), &bob_client, "bob").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    alice.send(place, Some("gardé"), &[]).await.unwrap();
    hide(&mut bob, place).await.unwrap();
    drop((alice, bob));
    server.shutdown().await;
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &alice_client, "alice").await;
    let mut bob = Session::open(server.local_addr(), &bob_client, "bob").await;
    let listed = list(&mut alice).await;
    assert_eq!(places(&listed.conversations), [place]);
    let last = listed.conversations[0]
        .parts()
        .last_message
        .as_ref()
        .unwrap();
    assert_eq!(
        last.content
            .as_text()
            .unwrap()
            .body()
            .map(MessageBody::as_str),
        Some("gardé")
    );
    assert!(list(&mut bob).await.conversations.is_empty());
    assert_eq!(direct_with(&mut bob, alice.user_id).await, place);
    server.shutdown().await;
}
