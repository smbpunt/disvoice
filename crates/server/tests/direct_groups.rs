//! Groups against a real server (F318, F319, F333): managed by their
//! creator alone, renamed, left; the oldest takes over a manager who
//! leaves; a group stays a group with two participants; nobody leaves a
//! direct message.

mod common;
mod direct_common;
mod files_common;
mod raw_common;
mod storage_common;

use common::{Client, config_with_admin};
use direct_common::{
    add, ask_direct, create_group, direct_with, group_with, leave, listed, mark_read, members,
    received, remove, rename, typing, typings, updates,
};
use disvoice_protocol::{
    ChannelId, ClientFrame, ClientMessage, ConversationChange, ConversationKind, DirectEvent,
    DirectRequest, ErrorCode, GroupInvitees, Nickname, ProfileRequest, RequestId, ServerMessage,
};
use files_common::{Session, stored_files};
use storage_common::start_server;
use tokio_tungstenite::tungstenite::Message;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// `rename_conversation` as a raw frame, the name as given.
fn rename_frame(channel_id: ChannelId, name: &str) -> String {
    let request = DirectRequest::RenameConversation {
        channel_id,
        name: Some(disvoice_protocol::ConversationName::new("x").unwrap()),
    };
    let frame = ClientFrame {
        request_id: RequestId(500),
        message: ClientMessage::Direct(request),
    };
    let text = serde_json::to_string(&frame).unwrap();
    text.replace("\"name\":\"x\"", &format!("\"name\":\"{name}\""))
}

/// F318: only the manager adds, removes and renames; a stranger finds
/// nothing; a name has 64 characters at most and is not empty (`null`
/// removes it);
/// the same name broadcasts nothing; the manager does not remove
/// themselves.
#[tokio::test]
async fn only_the_manager_manages_and_names_the_group() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let mut dave = Session::open(address, &Client::new(), "dave").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let (carol_id, dave_id) = (carol.user_id, dave.user_id);
    assert_eq!(
        add(&mut bob, place, dave_id).await,
        Err(ErrorCode::Forbidden)
    );
    assert_eq!(
        remove(&mut bob, place, carol_id).await,
        Err(ErrorCode::Forbidden)
    );
    assert_eq!(
        rename(&mut bob, place, Some("Moi")).await,
        Err(ErrorCode::Forbidden)
    );
    let unknown = ChannelId::new(9_999).unwrap();
    for target in [place, unknown] {
        assert_eq!(
            add(&mut dave, target, dave_id).await,
            Err(ErrorCode::NotFound)
        );
        assert_eq!(
            rename(&mut dave, target, None).await,
            Err(ErrorCode::NotFound)
        );
        assert_eq!(leave(&mut dave, target).await, Err(ErrorCode::NotFound));
    }
    let longest = "n".repeat(64);
    assert_eq!(rename(&mut alice, place, Some(&longest)).await, Ok(()));
    let renamed = updates(&received(&mut bob).await);
    assert_eq!(renamed.len(), 1, "{renamed:?}");
    assert_eq!(renamed[0].change, ConversationChange::Renamed);
    assert_eq!(
        renamed[0].name.as_ref().map(|n| n.as_str()),
        Some(longest.as_str())
    );
    for name in ["n".repeat(65), String::new()] {
        alice
            .raw
            .send_raw(Message::text(rename_frame(place, &name)))
            .await;
        let refused = alice
            .wait_for(|m| matches!(m, ServerMessage::Error { .. }))
            .await;
        assert!(
            matches!(
                refused,
                ServerMessage::Error {
                    error: ErrorCode::MalformedMessage,
                    ..
                }
            ),
            "{refused:?}"
        );
    }
    assert_eq!(rename(&mut alice, place, None).await, Ok(()));
    let unnamed = updates(&received(&mut bob).await);
    assert_eq!(unnamed.len(), 1);
    assert_eq!(unnamed[0].name, None);
    assert_eq!(rename(&mut alice, place, None).await, Ok(()));
    assert!(updates(&received(&mut bob).await).is_empty(), "same name");
    let me = alice.user_id;
    assert_eq!(
        remove(&mut alice, place, me).await,
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        remove(&mut alice, place, dave_id).await,
        Err(ErrorCode::NotFound)
    );
    assert_eq!(
        add(&mut alice, place, carol_id).await,
        Ok(()),
        "already there"
    );
    assert!(updates(&received(&mut bob).await).is_empty());
    server.shutdown().await;
}

/// F319: when the manager leaves, the oldest remaining participant manages
/// the group; the others hear who left and who manages now; the leaver
/// receives `conversation_closed` and no longer lists it.
#[tokio::test]
async fn the_oldest_participant_takes_over_a_leaving_manager() {
    let data = tempfile::tempdir().unwrap();
    let (server, clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    clock.advance_seconds(60);
    assert_eq!(add(&mut alice, place, dave.user_id).await, Ok(()));
    // Bob and carol arrived together, before dave: the smaller identifier.
    let oldest = bob.user_id.min(carol.user_id);
    assert_eq!(leave(&mut alice, place).await, Ok(()));
    let closed = received(&mut alice).await;
    assert!(
        closed.contains(&ServerMessage::Direct(DirectEvent::ConversationClosed {
            channel_id: place
        }))
    );
    assert!(listed(&mut alice, place).await.is_none());
    let seen = updates(&received(&mut bob).await);
    let last = seen.last().unwrap();
    assert_eq!(
        last.change,
        ConversationChange::Left {
            user_id: alice.user_id
        }
    );
    assert_eq!(last.manager, Some(oldest));
    assert!(
        !last
            .participants
            .as_slice()
            .iter()
            .any(|p| p.user_id == alice.user_id)
    );
    let still = listed(&mut carol, place).await.unwrap();
    assert_eq!(still.parts().manager, Some(oldest));
    server.shutdown().await;
}

/// F319: when the last participant leaves, the group goes with its
/// messages and its files; a new group that takes its identifier starts
/// empty, and nothing kept in memory under that identifier (unread,
/// reading, "typing") survives.
#[tokio::test]
async fn the_last_one_out_takes_the_group_away() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let upload = alice.upload(address, place, "photo.bin", b"contenu").await;
    let message = alice.send(place, Some("adieu"), &[upload]).await.unwrap();
    assert_eq!(mark_read(&mut bob, place, message.id).await, Ok(()));
    assert_eq!(typing(&mut bob, place).await, Ok(()));
    assert_eq!(stored_files(data.path()), 1);
    for member in [&mut alice, &mut bob, &mut carol] {
        assert_eq!(leave(member, place).await, Ok(()));
    }
    assert_eq!(stored_files(data.path()), 0, "its files went with it");
    let again = create_group(&mut alice, &[bob.user_id, carol.user_id], None).await;
    let again = again.unwrap();
    assert_eq!(
        again.parts().channel_id,
        place,
        "the identifier is taken again"
    );
    assert_eq!(again.parts().last_message, None);
    assert!(
        again
            .parts()
            .participants
            .as_slice()
            .iter()
            .all(|p| p.seen.is_none())
    );
    assert!(listed(&mut bob, place).await.is_none(), "empty: not yet");
    let first = alice.send(place, Some("neuf"), &[]).await.unwrap();
    let listed_again = listed(&mut bob, place).await.unwrap();
    assert_eq!(listed_again.parts().unread.count, 1);
    assert_eq!(storage_common::history(&mut bob, place).await, [first]);
    received(&mut alice).await;
    assert_eq!(typing(&mut bob, place).await, Ok(()), "no old slot");
    assert_eq!(typings(&received(&mut alice).await), [(place, bob.user_id)]);
    server.shutdown().await;
}

/// F319: a group of two stays a group, apart from the direct message of the
/// same pair; a direct message is not left.
#[tokio::test]
async fn a_group_of_two_is_not_the_direct_message_of_the_pair() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let group = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    assert_eq!(remove(&mut alice, group, carol.user_id).await, Ok(()));
    let pair = direct_with(&mut alice, bob.user_id).await;
    assert_ne!(pair, group);
    let kept = listed(&mut alice, group).await.unwrap();
    assert_eq!(kept.parts().kind, ConversationKind::Group);
    assert_eq!(members(&kept).len(), 2);
    assert_eq!(leave(&mut alice, pair).await, Err(ErrorCode::InvalidState));
    assert_eq!(leave(&mut bob, group).await, Ok(()));
    let alone = listed(&mut alice, group).await.unwrap();
    assert_eq!(members(&alone), [alice.user_id], "a group of one");
    let opened = ask_direct(
        &mut alice,
        DirectRequest::AddParticipant {
            channel_id: pair,
            user_id: carol.user_id,
        },
    );
    assert_eq!(
        opened.await,
        Err(ErrorCode::NotFound),
        "a direct message has no manager"
    );
    server.shutdown().await;
}

/// F333: a new nickname shows in the participants of every conversation,
/// read again or broadcast with the next change.
#[tokio::test]
async fn a_new_nickname_shows_in_the_conversations() {
    let data = tempfile::tempdir().unwrap();
    let (server, _clock) =
        start_server(config_with_admin(&Client::new(), GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let carol = Session::open(address, &Client::new(), "carol").await;
    let place = group_with(&mut alice, &[bob.user_id, carol.user_id]).await;
    let request = ProfileRequest::SetNickname {
        user_id: bob.user_id,
        nickname: Nickname::new("robert").unwrap(),
    };
    assert_eq!(bob.ask(ClientMessage::Profile(request)).await.0, Ok(()));
    let group = listed(&mut alice, place).await.unwrap();
    let bob_seen = group
        .parts()
        .participants
        .as_slice()
        .iter()
        .find(|p| p.user_id == bob.user_id)
        .unwrap()
        .nickname
        .clone();
    assert_eq!(bob_seen.as_str(), "robert");
    assert_eq!(rename(&mut alice, place, Some("Amis")).await, Ok(()));
    let update = updates(&received(&mut bob).await).pop().unwrap();
    let names: Vec<&str> = update
        .participants
        .as_slice()
        .iter()
        .map(|p| p.nickname.as_str())
        .collect();
    assert!(names.contains(&"robert"), "{names:?}");
    // The invitees of a group are checked by the protocol: 2 to 9.
    assert!(GroupInvitees::new(vec![bob.user_id]).is_err());
    server.shutdown().await;
}
