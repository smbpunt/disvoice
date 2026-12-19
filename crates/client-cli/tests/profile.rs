//! Profile from the command line against a real server (F278, F280, F281,
//! F285, F286): own nickname changed, status of the connected shown (an
//! invisible member absent), messages read with the current nicknames,
//! status chosen for a long connection, renames followed by `chat
//! listen`, refusal as a failing exit code.

mod support;

use disvoice_protocol::{Nickname, ProfileEvent, ProfileRequest, ServerMessage, Status};
use support::{Running, arguments, ask, cli, member, online, run, server, wait_for};

/// F278, F280, F281, F285, F286: the command line renames itself, lists
/// the connected with their status (Carol, invisible, absent), and reads a
/// message with the current nicknames of its author and of the mentioned
/// member.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nickname_status_and_shown_text_from_the_command_line() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let mut bob = member(&server, "bob").await;
    let channel = bob.welcome().server.channels[0].id.to_string();
    let away = ProfileRequest::SetStatus {
        status: Status::Away,
    };
    ask(&mut bob, away).await;
    let mut carol = member(&server, "carol").await;
    let invisible = ProfileRequest::SetStatus {
        status: Status::Invisible,
    };
    ask(&mut carol, invisible).await;

    cli(
        dir.path(),
        &server,
        "chat",
        &["send", &channel, "@bob salut"],
    )
    .await;
    cli(dir.path(), &server, "profile", &["set-nickname", "clea"]).await;
    let rename = ProfileRequest::SetNickname {
        user_id: bob.welcome().user_id,
        nickname: Nickname::new("robert").unwrap(),
    };
    ask(&mut bob, rename).await;

    let history = cli(dir.path(), &server, "chat", &["history", &channel]).await;
    assert!(history.contains(" clea : @robert salut"), "{history}");
    let listed = cli(dir.path(), &server, "channels", &["list"]).await;
    assert!(listed.contains(" robert (Member, absent)"), "{listed}");
    assert!(listed.contains(" clea (Member, en ligne)"), "{listed}");
    assert!(
        !listed.contains("carol"),
        "the invisible is absent: {listed}"
    );
    server.shutdown().await;
}

/// F285: `connect --status away` announces "Away" to the others.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_long_connection_takes_the_chosen_status() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let mut bob = member(&server, "bob").await;
    let args = arguments(dir.path(), &server, "connect", &["--status", "away"]);
    let _connect = Running::spawn(args);
    let clio = online(&mut bob, "clio").await;
    let status = wait_for(&mut bob, |message| match message {
        ServerMessage::Profile(ProfileEvent::StatusChanged { user_id, status })
            if *user_id == clio =>
        {
            Some(*status)
        }
        _ => None,
    })
    .await;
    assert_eq!(status, Status::Away);
    server.shutdown().await;
}

/// F280: `chat listen` shows an author renamed while it listens with the
/// new nickname, here on the edit of an earlier message.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chat_listen_follows_a_rename() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let mut bob = member(&server, "bob").await;
    let channel = bob.welcome().server.channels[0].id;
    let listen = Running::spawn(arguments(dir.path(), &server, "chat", &["listen"]));
    online(&mut bob, "clio").await;

    let body = |text: &str| disvoice_protocol::MessageBody::new(text).unwrap();
    bob.send_message(channel, body("salut")).await.unwrap();
    let sent = wait_for(&mut bob, |message| match message {
        ServerMessage::MessageCreated { message } => Some(message.id),
        _ => None,
    })
    .await;
    listen.line_with(" bob : salut").await;
    let rename = ProfileRequest::SetNickname {
        user_id: bob.welcome().user_id,
        nickname: Nickname::new("robert").unwrap(),
    };
    ask(&mut bob, rename).await;
    bob.edit_message(sent, body("salut !")).await.unwrap();
    let line = listen.line_with("salut !").await;
    assert!(line.contains(" robert : salut ! (modifié)"), "{line}");
    server.shutdown().await;
}

/// F04, F278: a nickname already taken is refused, and the command fails
/// with a non-zero exit code.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_taken_nickname_fails_the_command() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let dir = tempfile::tempdir().unwrap();
    let _bob = member(&server, "bob").await;
    let output = run(dir.path(), &server, "profile", &["set-nickname", "bob"]).await;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("NicknameTaken"), "{stderr}");
    server.shutdown().await;
}
