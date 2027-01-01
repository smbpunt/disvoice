//! Ends of a share that the sharer did not ask for, end to end against a real
//! server: voice left or changed while sharing, shared window closed (F124,
//! F555).

use std::time::Duration;

use super::admin::redeem;
use super::alerts::{self, heard_in_voice, heard_once, in_salon, moderate, notice_is, server};
use super::share::{participant, share, shares, sharing_client};
use super::voice::{connected, join_salon};
use super::{Client, channel};
use crate::app::intent::{Intent, Moderation, ShareIntent};
use crate::audio::CueKind;
use crate::media::SourceEnd;

/// Enough for an answer of the server that would say something.
const QUIET: Duration = Duration::from_millis(400);

/// Joins this voice channel, without waiting for anything else.
async fn join(client: &mut Client, name: &str) {
    let room = channel(&client.views.borrow(), name).expect("channel").id;
    client.send(Intent::JoinVoice(room));
    client
        .wait("in the other channel", |view| {
            let there = view.voice.as_ref().is_some_and(|bar| bar.channel == room);
            there && connected(view)
        })
        .await;
}

/// Nothing is said, nor will be, and nothing is shared any more.
async fn silent(client: &Client, what: &str) {
    tokio::time::sleep(QUIET).await;
    let view = client.views.borrow().clone();
    assert_eq!(view.notice, None, "{what}");
    assert!(view.share.sending.is_none(), "{what}");
}

/// F124: another channel, or no more voice, while sharing: the share is over
/// for everyone, and there is nothing to say of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_left_with_its_channel_says_nothing() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, _system) = sharing_client(1).await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    join_salon(&mut bob).await;
    for _ in 0..3 {
        join(&mut alice, "salon").await;
        participant(&mut bob, "alice").await;
        share(&mut alice).await;
        join(&mut alice, "jeux").await;
        silent(&alice, "channel changed").await;
        assert!(shares(&bob.views.borrow()).is_empty());
    }
    join(&mut alice, "salon").await;
    share(&mut alice).await;
    alice.send(Intent::LeaveVoice);
    alice.wait("voice left", |view| view.voice.is_none()).await;
    silent(&alice, "voice left").await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// F124: ended by an admin (moved, taken out of the voice channel, share
/// stopped just as its sharer stops it): the banner of the admin is the only
/// thing said, and it stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_ended_by_an_admin_says_only_that() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let token = server.admin_token().expect("first-start token");
    let (mut alice, _system) = sharing_client(1).await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    redeem(&mut bob, &token.to_hex()).await;
    join_salon(&mut alice).await;
    let alice_id = participant(&mut bob, "alice").await;
    let games = channel(&bob.views.borrow(), "jeux").expect("channel").id;

    share(&mut alice).await;
    moderate(&mut bob, Moderation::Move(alice_id, games), alice_id).await;
    only_says(
        &mut alice,
        "Un modérateur de « Chez nous » vous a déplacé dans « jeux »",
    )
    .await;

    share(&mut alice).await;
    bob.send(Intent::Moderate(Moderation::RemoveFromVoice(alice_id)));
    only_says(
        &mut alice,
        "Un modérateur de « Chez nous » vous a sorti du canal vocal",
    )
    .await;

    join_salon(&mut alice).await;
    for _ in 0..5 {
        share(&mut alice).await;
        let shown = alice.views.borrow().notice.clone();
        if let Some(notice) = shown {
            alice.send(notice.dismiss);
        }
        bob.wait("share seen", |view| !shares(view).is_empty())
            .await;
        bob.send(Intent::Share(ShareIntent::StopOther(alice_id)));
        alice.send(Intent::Share(ShareIntent::Stop));
        bob.wait("share over", |view| shares(view).is_empty()).await;
        tokio::time::sleep(QUIET).await;
        for client in [&alice, &bob] {
            let said = client.views.borrow().said().unwrap_or_default().to_owned();
            assert!(!said.starts_with("Arrêt du partage impossible"), "{said}");
        }
    }

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}

/// `banner` is said, and nothing takes its place.
async fn only_says(client: &mut Client, banner: &str) {
    notice_is(client, banner).await;
    tokio::time::sleep(QUIET).await;
    let view = client.views.borrow().clone();
    assert_eq!(view.said(), Some(banner));
    assert!(view.share.sending.is_none());
}

/// F124: the connection to the server is lost while sharing: the server is
/// said to be offline, not the stop to have failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_share_lost_with_its_server_is_not_a_failed_stop() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, _system) = sharing_client(1).await;
    alice.add_server(&server, "alice").await;
    join_salon(&mut alice).await;
    share(&mut alice).await;
    server.shutdown().await;
    alice
        .wait("share over", |view| view.share.sending.is_none())
        .await;
    tokio::time::sleep(QUIET).await;
    let said = alice.views.borrow().said().unwrap_or_default().to_owned();
    assert!(!said.starts_with("Arrêt du partage impossible"), "{said}");
    alice.shutdown().await;
}

/// F555: the shared window closes: the share is over for everyone within two
/// seconds, its sharer reads why, and both hear it once. A stop that the sharer
/// wanted makes no sound.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_closed_window_ends_the_share_out_loud() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, alice_system) = sharing_client(1).await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    let mut alice_sound = in_salon(&mut alice).await;
    let mut bob_sound = in_salon(&mut bob).await;
    let joined = heard_in_voice(&mut alice_sound).await;
    assert_eq!(joined, Some(CueKind::Joined));

    share(&mut alice).await;
    heard_once(&mut bob_sound, CueKind::ShareStarted).await;
    alice_system.end_source(SourceEnd::Closed);
    let over = bob.wait("share over", |view| shares(view).is_empty());
    tokio::time::timeout(Duration::from_secs(2), over)
        .await
        .expect("within two seconds");
    heard_once(&mut alice_sound, CueKind::ShareInterrupted).await;
    heard_once(&mut bob_sound, CueKind::ShareInterrupted).await;
    let closed = "La fenêtre partagée s'est fermée : partage arrêté";
    let view = notice_is(&mut alice, closed).await;
    assert!(view.share.sending.is_none());
    assert_eq!(bob.views.borrow().notice, None);

    share(&mut alice).await;
    heard_once(&mut bob_sound, CueKind::ShareStarted).await;
    alice.send(Intent::Share(ShareIntent::Stop));
    bob.wait("share over", |view| shares(view).is_empty()).await;
    alerts::silent(&mut alice_sound).await;
    alerts::silent(&mut bob_sound).await;

    alice.shutdown().await;
    bob.shutdown().await;
    server.shutdown().await;
}
