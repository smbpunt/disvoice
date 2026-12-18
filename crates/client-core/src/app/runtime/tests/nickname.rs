//! Nickname end to end, from the application, against a real server
//! (F278, F280, F281, F283): Alice renames herself, Bob sees her messages
//! and the mentions of her already shown change without reloading; an
//! admin renames Bob, who sees the banner and hears "Profile changed by an
//! admin".

use std::time::Duration;

use disvoice_protocol::UserId;

use super::admin::redeem;
use super::{Client, server, shown};
use crate::app::intent::{Field, Intent, ProfileIntent};
use crate::app::view::{AppView, Look};
use crate::audio::fake_device::FakeStream;

/// Authors of the messages of the displayed chat.
fn authors(view: &AppView) -> Vec<String> {
    shown(view)
        .and_then(|server| server.chat())
        .map(|chat| {
            chat.messages
                .iter()
                .map(|message| message.author.clone())
                .collect()
        })
        .unwrap_or_default()
}

/// Identifier of an online member, read from the members column.
fn member(view: &AppView, name: &str) -> Option<UserId> {
    shown(view)?
        .members
        .members
        .iter()
        .find(|member| member.name == name)
        .map(|member| member.user)
}

/// `who` asks the server to rename `whom` to `nickname`.
fn rename(who: &Client, whom: UserId, nickname: &str) {
    let server = shown(&who.views.borrow())
        .map(|server| server.id)
        .expect("server displayed");
    who.send(Intent::Profile(ProfileIntent::SetNickname {
        server,
        user: whom,
        nickname: nickname.to_owned(),
    }));
}

/// F278, F280: Alice renames herself; Bob, without reloading, sees her
/// message already shown and the online list change, Alice too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_rename_reaches_the_messages_already_shown() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    alice.send(Intent::Edit(Field::Composer, "bonjour".into()));
    alice.send(Intent::SendDraft);
    bob.wait("message from alice", |view| authors(view) == ["alice"])
        .await;

    let view = alice
        .wait("alice online", |view| member(view, "alice").is_some())
        .await;
    let me = member(&view, "alice").expect("alice");
    rename(&alice, me, "Alicia");
    bob.wait("message renamed at Bob", |view| {
        authors(view) == ["Alicia"] && member(view, "Alicia").is_some()
    })
    .await;
    let view = alice
        .wait("message renamed at Alice", |view| {
            authors(view) == ["Alicia"]
        })
        .await;
    assert_eq!(view.notice, None);
    assert!(view.nickname_notes.is_empty());

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// `@nickname` pieces of the displayed chat, and highlighted or not.
fn mentions(view: &AppView) -> Vec<(String, bool)> {
    let Some(chat) = shown(view).and_then(|server| server.chat()) else {
        return Vec::new();
    };
    chat.messages
        .iter()
        .flat_map(|message| message.text.runs())
        .filter_map(|run| match run.look {
            Look::Member { mentioned, .. } => Some((run.text.clone(), mentioned)),
            Look::Text(_) | Look::Everyone(_) | Look::Code | Look::Link(_) | Look::Hidden(_) => {
                None
            }
        })
        .collect()
}

/// F281: Bob mentions Alice; Alice renames herself; the mention already
/// shown at Bob changes without reloading and stays highlighted, at Alice
/// too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_rename_reaches_the_mentions_already_shown() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    bob.wait("alice online", |view| member(view, "alice").is_some())
        .await;
    bob.send(Intent::Edit(Field::Composer, "salut @alice !".into()));
    bob.send(Intent::SendDraft);
    let highlighted = |name: &str| vec![(format!("@{name}"), true)];
    bob.wait("mention shown at Bob", |view| {
        mentions(view) == highlighted("alice")
    })
    .await;
    let view = alice
        .wait("mention shown at Alice", |view| {
            mentions(view) == highlighted("alice")
        })
        .await;

    let me = member(&view, "alice").expect("alice");
    rename(&alice, me, "Alicia");
    bob.wait("mention renamed at Bob", |view| {
        mentions(view) == highlighted("Alicia")
    })
    .await;
    alice
        .wait("mention renamed at Alice", |view| {
            mentions(view) == highlighted("Alicia")
        })
        .await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F283, F134, F135: an admin renames Bob, who sees the banner and hears
/// the sound; neither the admin nor a third member sees or hears anything.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_rename_by_an_admin_is_shown_and_heard_by_its_target() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let mut alice = Client::launch().await;
    let mut bob = Client::launch().await;
    let mut carole = Client::launch().await;
    alice.add_server(&server, "alice").await;
    redeem(&mut alice, &token.to_hex()).await;
    bob.add_server(&server, "bob").await;
    carole.add_server(&server, "carole").await;
    let view = alice
        .wait("bob online", |view| member(view, "bob").is_some())
        .await;
    let target = member(&view, "bob").expect("bob");
    carole
        .wait("bob online at Carole", |view| member(view, "bob").is_some())
        .await;
    // Only the sounds played from now on count.
    while alice.streams.try_recv().is_ok() || carole.streams.try_recv().is_ok() {}
    rename(&alice, target, "Bobby");

    bob.wait("banner at Bob", |view| {
        view.notice.as_deref() == Some("Un admin a changé votre pseudo en Bobby.")
            && member(view, "Bobby").is_some()
    })
    .await;
    let FakeStream::Output { mut source, .. } = bob.stream().await else {
        panic!("output expected for the sound");
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    let mut played = vec![0.0_f32; 48_000 / 10];
    source.fill(&mut played, |sample| sample);
    assert!(played.iter().any(|sample| sample.abs() > 0.01));
    for (name, client) in [("Alice", &mut alice), ("Carole", &mut carole)] {
        let view = client
            .wait("bob renamed", |view| member(view, "Bobby").is_some())
            .await;
        assert_eq!(view.notice, None, "{name}");
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(alice.streams.try_recv().is_err(), "no sound at Alice");
    assert!(carole.streams.try_recv().is_err(), "no sound at Carole");

    alice.shutdown().await;
    bob.shutdown().await;
    carole.shutdown().await;
    server.shutdown().await;
}
