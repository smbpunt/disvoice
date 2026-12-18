//! Nickname (T102, F278 to F280, F283), against a real server: the change
//! reaches every reading, the uniqueness ignores the case, a login never
//! renames a known identity, an admin renames a member.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{ClientMessage, Emoji, ErrorCode, Reply, ServerMessage, UserId};
use files_common::Session;
use profile_common::{
    GENERAL, fence, fetch_profile, is_any_rename, is_moderated, is_renamed, post_reply, rename,
    rename_self, set_nickname,
};
use raw_common::Received;

/// Message, quoted message, reactors and largest files of the storage
/// follow the new nickname of their author (F280).
#[tokio::test]
async fn every_reading_shows_the_new_nickname() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &admin, "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let general = alice.channel("général");
    let upload = alice
        .upload(address, general, "notes.txt", b"contenu")
        .await;
    let first = alice
        .send(general, Some("bonjour"), &[upload])
        .await
        .unwrap();
    let reply = post_reply(&mut bob, "réponse", Some(first.id)).await;
    let emoji = Emoji::new("👍").unwrap();
    let react = ClientMessage::AddReaction {
        message_id: first.id,
        emoji,
    };
    alice.ask(react).await.0.unwrap();
    let (answer, _) = rename_self(&mut alice, "alicia").await;
    assert_eq!(answer, Ok(()));
    bob.wait_for(|m| is_renamed(m, alice.user_id, "alicia"))
        .await;

    let page = storage_common::history(&mut bob, general).await;
    let old = page.iter().find(|m| m.id == first.id).unwrap();
    assert_eq!(old.author_nickname.as_str(), "alicia");
    let quoting = page.iter().find(|m| m.id == reply.id).unwrap();
    let Some(Reply::Available {
        author_nickname, ..
    }) = &quoting.reply
    else {
        panic!("quoted message expected: {:?}", quoting.reply);
    };
    assert_eq!(author_nickname.as_str(), "alicia");
    let fetch = ClientMessage::FetchReactors {
        message_id: first.id,
        emoji,
    };
    bob.ask(fetch).await.0.unwrap();
    let ServerMessage::Reactors { users, .. } = bob
        .wait_for(|m| matches!(m, ServerMessage::Reactors { .. }))
        .await
    else {
        unreachable!()
    };
    assert_eq!(users[0].nickname.as_str(), "alicia");
    let report = storage_common::fetch(&mut alice).await.unwrap();
    assert_eq!(report.largest[0].author_nickname.as_str(), "alicia");
    server.shutdown().await;
}

/// A nickname of another identity is refused whatever its case; the old
/// nickname of a renamed member is free at once (F04, F278).
#[tokio::test]
async fn taken_nicknames_are_refused_and_old_ones_freed() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let (answer, _) = rename_self(&mut bob, "ALICE").await;
    assert_eq!(answer, Err(ErrorCode::NicknameTaken));
    let (answer, _) = rename_self(&mut alice, "alicia").await;
    assert_eq!(answer, Ok(()));
    let (answer, _) = rename_self(&mut bob, "alice").await;
    assert_eq!(answer, Ok(()));
    let profile = fetch_profile(&mut alice, bob.user_id).await.unwrap();
    assert_eq!(profile.nickname.as_str(), "alice");
    server.shutdown().await;
}

/// Changing only the case of one's nickname is accepted and broadcast; the
/// very same nickname is accepted with its `ack` alone, and nothing is
/// broadcast (F278, N6).
#[tokio::test]
async fn own_case_is_broadcast_and_same_nickname_is_not() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let alice_id = alice.user_id;
    let (answer, before) = rename_self(&mut alice, "Alice").await;
    assert_eq!(answer, Ok(()));
    if !before.iter().any(|m| is_renamed(m, alice_id, "Alice")) {
        alice.wait_for(|m| is_renamed(m, alice_id, "Alice")).await;
    }
    bob.wait_for(|m| is_renamed(m, alice_id, "Alice")).await;
    // The very same nickname: the requester gets its `ack` and nothing
    // else, the others get nothing.
    let (answer, before) = rename_self(&mut alice, "Alice").await;
    assert_eq!(answer, Ok(()));
    assert!(before.is_empty(), "{before:?}");
    let seen = fence(&mut bob, &mut [&mut alice]).await;
    assert!(!seen[0].iter().any(is_any_rename), "{:?}", seen[0]);
    let seen = fence(&mut alice, &mut [&mut bob]).await;
    assert!(!seen[0].iter().any(is_any_rename), "{:?}", seen[0]);
    server.shutdown().await;
}

/// Next answer to request `id`.
async fn answer_to(session: &mut Session, id: u32) -> Result<(), ErrorCode> {
    loop {
        match session.next().await {
            ServerMessage::Ack { request_id } if request_id.0 == id => return Ok(()),
            ServerMessage::Error {
                request_id: Some(request_id),
                error,
            } if request_id.0 == id => return Err(error),
            _ => {}
        }
    }
}

/// Two simultaneous requests of the same nickname: only one is accepted.
#[tokio::test]
async fn simultaneous_requests_accept_only_one() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let (to_alice, to_bob) = (
        set_nickname(alice.user_id, "carole"),
        set_nickname(bob.user_id, "Carole"),
    );
    tokio::join!(alice.raw.send(900, to_alice), bob.raw.send(900, to_bob));
    let (first, second) = tokio::join!(answer_to(&mut alice, 900), answer_to(&mut bob, 900));
    let mut answers = [first, second];
    answers.sort_by_key(Result::is_err);
    assert_eq!(answers, [Ok(()), Err(ErrorCode::NicknameTaken)]);
    server.shutdown().await;
}

/// The server is the authority on the nickname of a known identity: a
/// reconnection with its old nickname, then with a nickname taken by
/// another, keeps it, without error (F279).
#[tokio::test]
async fn a_reconnection_keeps_the_server_nickname() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let client = Client::new();
    let mut alice = Session::open(server.local_addr(), &client, "alice").await;
    let _bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    rename_self(&mut alice, "alicia").await.0.unwrap();
    drop(alice);
    let again = Session::open(server.local_addr(), &client, "alice").await;
    assert_eq!(again.nickname.as_str(), "alicia");
    drop(again);
    let again = Session::open(server.local_addr(), &client, "bob").await;
    assert_eq!(again.nickname.as_str(), "alicia");
    let me = again
        .server
        .users
        .iter()
        .find(|u| u.user_id == again.user_id);
    assert_eq!(me.map(|u| u.nickname.as_str()), Some("alicia"));
    server.shutdown().await;
}

/// A new identity asking for a nickname taken by another, in any case:
/// `nickname_taken`, and the connection closes.
#[tokio::test]
async fn a_new_identity_with_a_taken_nickname_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let _alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let error = profile_common::refused_login(server.local_addr(), &Client::new(), "ALICE").await;
    assert_eq!(error, ErrorCode::NicknameTaken);
    server.shutdown().await;
}

/// A member cannot rename another, even an unknown one (the right comes
/// first); an admin renaming an unknown user gets `not_found` (F283).
#[tokio::test]
async fn members_cannot_rename_others_and_unknown_users_are_not_found() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &admin, "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let unknown = UserId::new(999).unwrap();
    let (answer, _) = rename(&mut bob, alice.user_id, "chef").await;
    assert_eq!(answer, Err(ErrorCode::Forbidden));
    let (answer, _) = rename(&mut bob, unknown, "chef").await;
    assert_eq!(answer, Err(ErrorCode::Forbidden));
    let (answer, _) = rename(&mut alice, unknown, "chef").await;
    assert_eq!(answer, Err(ErrorCode::NotFound));
    let profile = fetch_profile(&mut bob, alice.user_id).await.unwrap();
    assert_eq!(profile.nickname.as_str(), "alice");
    server.shutdown().await;
}

/// An admin renames a member: `nickname_changed` to every session, then
/// `profile_moderated` to the target alone; renaming themselves, no
/// `profile_moderated` (F283).
#[tokio::test]
async fn an_admin_renames_a_member() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &admin, "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let mut carol = Session::open(server.local_addr(), &Client::new(), "carol").await;
    let target = bob.user_id;
    let (answer, before) = rename(&mut alice, target, "robert").await;
    assert_eq!(answer, Ok(()));
    bob.wait_for(|m| is_renamed(m, target, "robert")).await;
    assert!(is_moderated(&bob.next().await));
    let mut seen = fence(&mut bob, &mut [&mut alice, &mut carol]).await;
    seen[0].extend(before);
    for received in &seen {
        assert!(received.iter().any(|m| is_renamed(m, target, "robert")));
        assert!(!received.iter().any(is_moderated), "{received:?}");
    }
    let alice_id = alice.user_id;
    let (answer, before) = rename_self(&mut alice, "alicia").await;
    assert_eq!(answer, Ok(()));
    let mut seen = fence(&mut carol, &mut [&mut alice, &mut bob]).await;
    seen[0].extend(before);
    for received in &seen {
        assert!(received.iter().any(|m| is_renamed(m, alice_id, "alicia")));
        assert!(!received.iter().any(is_moderated), "{received:?}");
    }
    server.shutdown().await;
}

/// A target renamed while offline gets nothing held for it, and finds its
/// new nickname in `welcome` at its return (F283, N5).
#[tokio::test]
async fn an_offline_target_finds_its_nickname_at_its_return() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &admin, "alice").await;
    let client = Client::new();
    let bob = Session::open(server.local_addr(), &client, "bob").await;
    let target = bob.user_id;
    drop(bob);
    alice
        .wait_for(|m| matches!(m, ServerMessage::UserDisconnected { .. }))
        .await;
    let (answer, _) = rename(&mut alice, target, "robert").await;
    assert_eq!(answer, Ok(()));
    let mut bob = Session::open(server.local_addr(), &client, "bob").await;
    assert_eq!(bob.nickname.as_str(), "robert");
    let seen = fence(&mut alice, &mut [&mut bob]).await;
    assert!(!seen[0].iter().any(is_moderated), "{:?}", seen[0]);
    server.shutdown().await;
}

/// A banned member is renamed by an admin like any member; their profile
/// gives the new nickname.
#[tokio::test]
async fn a_banned_member_can_be_renamed() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &admin, "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let mut carol = Session::open(server.local_addr(), &Client::new(), "carol").await;
    let target = bob.user_id;
    let ban = ClientMessage::Ban {
        user_id: target,
        duration: disvoice_protocol::BanDuration::Permanent,
    };
    alice.ask(ban).await.0.unwrap();
    assert!(matches!(bob.raw.receive().await, Received::Message(_)));
    let (answer, _) = rename(&mut alice, target, "robert").await;
    assert_eq!(answer, Ok(()));
    carol.wait_for(|m| is_renamed(m, target, "robert")).await;
    let profile = fetch_profile(&mut carol, target).await.unwrap();
    assert_eq!(profile.nickname.as_str(), "robert");
    server.shutdown().await;
}

/// A rename followed at once by the connection of a third party: its
/// `welcome` lists the renamed member under the new nickname.
#[tokio::test]
async fn a_connection_right_after_a_rename_sees_the_new_nickname() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &admin, "alice").await;
    let bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let (answer, _) = rename(&mut alice, bob.user_id, "robert").await;
    assert_eq!(answer, Ok(()));
    let carol = Session::open(server.local_addr(), &Client::new(), "carol").await;
    let listed = carol.server.users.iter().find(|u| u.user_id == bob.user_id);
    assert_eq!(listed.map(|u| u.nickname.as_str()), Some("robert"));
    server.shutdown().await;
}
