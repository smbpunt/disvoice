//! A group without any message, against a real server (T135, F319, F322):
//! only its creator sees it; for the others it does not exist until its
//! first message, which brings it with that message; a member added to an
//! empty group waits for it too, one added to a written group sees it at
//! once; its creator leaving it deletes it; a ban never hands it over.

mod blocking_common;
mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use blocking_common::{ban, unban};
use common::{Client, config_with_admin};
use direct_common::{
    add, chat_events, create_group, hide, leave, listed, members, received, remove, rename, typing,
};
use disvoice_protocol::{
    ChannelId, ClientMessage, DirectEvent, ErrorCode, HistoryAnchor, ServerMessage,
};
use files_common::Session;
use storage_common::{history, start_server};

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";
const UNKNOWN: Result<(), ErrorCode> = Err(ErrorCode::NotFound);

/// Every request an invitee could make about `place`: each answers as for
/// an unknown identifier (F330).
async fn knows_nothing_of(session: &mut Session, place: ChannelId) {
    let fetch = ClientMessage::FetchHistory {
        channel_id: place,
        anchor: HistoryAnchor::Latest,
    };
    assert_eq!(session.ask(fetch).await.0, UNKNOWN, "history");
    assert_eq!(
        session.send(place, Some("moi ?"), &[]).await.map(|_| ()),
        UNKNOWN
    );
    assert_eq!(typing(session, place).await, UNKNOWN, "typing");
    assert_eq!(hide(session, place).await, UNKNOWN, "hide");
    assert_eq!(leave(session, place).await, UNKNOWN, "leave");
    assert!(listed(session, place).await.is_none(), "not listed");
}

/// F322: an empty group exists for its creator only, who sees every
/// participant; the others receive nothing of it (creation, rename, add)
/// and every request of theirs is that of an unknown identifier, even at
/// their next connection. The first message of the creator makes it
/// appear: `conversation_opened`, then the message, readable (F320).
#[tokio::test]
async fn an_empty_group_appears_to_the_others_at_its_first_message() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let bob_client = Client::new();
    let mut bob = Session::open(address, &bob_client, "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let mut dave = Session::open(address, &Client::new(), "dave").await;
    let group = create_group(&mut alice, &[bob.user_id, carol.user_id], None)
        .await
        .unwrap();
    let place = group.parts().channel_id;
    assert_eq!(members(&group).len(), 3, "the creator sees everyone");
    assert!(listed(&mut alice, place).await.is_some());
    assert_eq!(rename(&mut alice, place, Some("Amis")).await, Ok(()));
    assert_eq!(add(&mut alice, place, dave.user_id).await, Ok(()));
    for invitee in [&mut bob, &mut dave] {
        let seen = received(invitee).await;
        assert!(chat_events(&seen).is_empty(), "{seen:?}");
        knows_nothing_of(invitee, place).await;
    }
    drop(bob);
    let mut bob = Session::open(address, &bob_client, "bob").await;
    knows_nothing_of(&mut bob, place).await;
    let first = alice.send(place, Some("bienvenue"), &[]).await.unwrap();
    for invitee in [&mut bob, &mut dave] {
        let seen = chat_events(&received(invitee).await)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(seen.len(), 2, "{seen:?}");
        assert!(matches!(
            &seen[0],
            ServerMessage::Direct(DirectEvent::ConversationOpened { conversation })
                if conversation.parts().channel_id == place
                    && conversation.parts().unread.count == 1
        ));
        assert_eq!(
            seen[1],
            ServerMessage::MessageCreated {
                message: first.clone()
            }
        );
        assert_eq!(history(invitee, place).await, std::slice::from_ref(&first));
    }
    assert!(bob.send(place, Some("salut"), &[]).await.is_ok());
    server.shutdown().await;
}

/// F322: added to a group already written to, a member sees it at once;
/// removed from an empty group, a member hears nothing of it.
#[tokio::test]
async fn an_add_shows_a_written_group_at_once_and_a_removal_from_an_empty_one_says_nothing() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let mut dave = Session::open(address, &Client::new(), "dave").await;
    let empty = create_group(&mut alice, &[bob.user_id, carol.user_id], None)
        .await
        .unwrap()
        .parts()
        .channel_id;
    assert_eq!(remove(&mut alice, empty, bob.user_id).await, Ok(()));
    let seen = received(&mut bob).await;
    assert!(chat_events(&seen).is_empty(), "{seen:?}");
    alice.send(empty, Some("écrit"), &[]).await.unwrap();
    received(&mut dave).await;
    assert_eq!(add(&mut alice, empty, dave.user_id).await, Ok(()));
    let opened = dave
        .wait_for(|m| {
            matches!(
                m,
                ServerMessage::Direct(DirectEvent::ConversationOpened { .. })
            )
        })
        .await;
    assert!(matches!(
        opened,
        ServerMessage::Direct(DirectEvent::ConversationOpened { conversation })
            if conversation.parts().channel_id == empty
    ));
    assert!(dave.send(empty, Some("me voilà"), &[]).await.is_ok());
    server.shutdown().await;
}

/// F319, F322: the creator who leaves a group still without any message
/// deletes it: the others never hear of it, and its identifier is free
/// again.
#[tokio::test]
async fn the_creator_leaving_an_empty_group_deletes_it() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let invitees = [bob.user_id, carol.user_id];
    let place = create_group(&mut alice, &invitees, None)
        .await
        .unwrap()
        .parts()
        .channel_id;
    assert_eq!(leave(&mut alice, place).await, Ok(()));
    assert!(listed(&mut alice, place).await.is_none());
    let seen = received(&mut bob).await;
    assert!(chat_events(&seen).is_empty(), "{seen:?}");
    knows_nothing_of(&mut bob, place).await;
    let again = create_group(&mut alice, &invitees, None).await.unwrap();
    assert_eq!(again.parts().channel_id, place, "deleted: taken again");
    server.shutdown().await;
}

/// F322, F332: a ban of the creator of an empty group hands it to nobody:
/// it stays theirs, still unknown to the others, and they find it again,
/// as its manager, once unbanned.
#[tokio::test]
async fn a_banned_creator_keeps_their_empty_group() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let (server, _clock) = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let alice_client = Client::new();
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let alice_id = alice.user_id;
    let place = create_group(&mut alice, &[bob.user_id, carol.user_id], None)
        .await
        .unwrap()
        .parts()
        .channel_id;
    ban(&mut root, alice_id).await;
    let seen = received(&mut bob).await;
    assert!(chat_events(&seen).is_empty(), "{seen:?}");
    knows_nothing_of(&mut bob, place).await;
    unban(&mut root, alice_client.identity.public_key()).await;
    drop(alice);
    let mut alice = Session::open(address, &alice_client, "alice").await;
    let kept = listed(&mut alice, place).await.unwrap();
    assert_eq!(kept.parts().manager, Some(alice_id));
    server.shutdown().await;
}
