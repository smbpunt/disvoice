//! The icon near the clock, its menu and the badge end to end (F351, F352,
//! F354, F356), against a real server: they follow the screen, each called
//! only when it changes; "Quit" from the menu leaves the voice and
//! disconnects, seen by another client.

use disvoice_protocol::Status;

use super::desktop::{launch, post, wait_system};
use super::presence::status_of;
use super::voice::connected;
use super::{Client, channel, server};
use crate::app::desktop::tray_intent;
use crate::app::intent::Intent;
use crate::app::view::AppView;
use crate::desktop::fake::FakeTray;
use crate::desktop::{Badge, TrayAction, TrayVoice};

/// F351, F352, F356: in voice, the icon shows it; "Quit" from its menu
/// leaves the voice and disconnects, which the other client sees; the
/// interface is told to end.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quit_from_the_menu_leaves_the_voice_and_disconnects() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, system) = launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    assert_eq!(system.tray.voice(), Some(TrayVoice::OutOfVoice));
    let view = alice
        .wait("salon", |view| channel(view, "salon").is_some())
        .await;
    alice.send(Intent::JoinVoice(
        channel(&view, "salon").expect("salon").id,
    ));
    alice.wait("alice in voice", connected).await;
    let tray = system.tray.clone();
    wait_system(&mut alice, "icon in voice", move || {
        tray.voice() == Some(TrayVoice::InVoice)
    })
    .await;
    let in_salon = |view: &AppView| {
        channel(view, "salon")
            .is_some_and(|salon| salon.participants.iter().any(|p| p.name == "alice"))
    };
    bob.wait("alice in the salon", in_salon).await;
    let menu = system.tray.menu().expect("menu set");
    assert!(menu.entries().any(|entry| entry.action == TrayAction::Quit));
    alice.send(tray_intent(TrayAction::Quit).expect("quit sends an intent"));
    alice.wait("told to end", |view| view.desktop.quit).await;
    bob.wait("alice gone from the salon", |view| !in_salon(view))
        .await;
    bob.wait("alice offline", |view| status_of(view, "alice").is_none())
        .await;
    alice.shutdown().await;
    bob.shutdown().await;
}

/// F354: a message from Bob in a room Alice does not display puts the dot
/// on the badge; displayed, it goes. The icon is not even called.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_badge_follows_a_real_unread() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, system) = launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    let badge = system.badge.clone();
    wait_system(&mut alice, "nothing unread", move || {
        badge.badge() == Some(Badge::Nothing)
    })
    .await;
    let view = bob
        .wait("accueil", |view| channel(view, "accueil").is_some())
        .await;
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::OpenHome);
    let shown = system.tray.shown();
    post(&mut bob, accueil, "quelqu'un ?");
    let badge = system.badge.clone();
    wait_system(&mut alice, "dot on the badge", move || {
        badge.badge() == Some(Badge::Dot)
    })
    .await;
    alice.send(Intent::SelectServer(alice.views.borrow().servers[0].id));
    alice.send(Intent::SelectChannel(accueil));
    let badge = system.badge.clone();
    wait_system(&mut alice, "read, no dot", move || {
        badge.badge() == Some(Badge::Nothing)
    })
    .await;
    assert_eq!(system.tray.shown(), shown);
    assert_eq!(system.tray.voice(), Some(TrayVoice::OutOfVoice));
    alice.shutdown().await;
    bob.shutdown().await;
}

/// F351: the microphone muted out of voice, the system is not called: the
/// image is the same. In voice it shows at once, and leaves with the call.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_icon_is_only_called_when_its_image_changes() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, system) = launch().await;
    alice.add_server(&server, "alice").await;
    let view = alice
        .wait("salon", |view| channel(view, "salon").is_some())
        .await;
    let entry_unmutes = |tray: &FakeTray| {
        tray.menu().is_some_and(|menu| {
            menu.entries().any(|entry| {
                entry.action == TrayAction::ToggleMic && entry.label == "Rétablir le micro"
            })
        })
    };
    assert_eq!(system.tray.shown(), 1, "at launch");
    alice.send(Intent::ToggleMic);
    let tray = system.tray.clone();
    wait_system(&mut alice, "microphone muted", move || entry_unmutes(&tray)).await;
    assert_eq!(system.tray.shown(), 1, "out of voice, the same image");
    alice.send(Intent::JoinVoice(
        channel(&view, "salon").expect("salon").id,
    ));
    let tray = system.tray.clone();
    wait_system(&mut alice, "muted in voice", move || {
        tray.voice() == Some(TrayVoice::MicMuted)
    })
    .await;
    alice.send(Intent::LeaveVoice);
    let tray = system.tray.clone();
    wait_system(&mut alice, "out of voice", move || {
        tray.voice() == Some(TrayVoice::OutOfVoice)
    })
    .await;
    alice.shutdown().await;
}

/// F354, F352: the badge follows the unreads of the connected servers; a
/// status chosen from the menu is checked there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_badge_and_the_menu_follow_the_engine() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, system) = launch().await;
    alice.add_server(&server, "alice").await;
    let badge = system.badge.clone();
    wait_system(&mut alice, "no unread", move || {
        badge.badge() == Some(Badge::Nothing)
    })
    .await;
    alice.send(tray_intent(TrayAction::Status(Status::DoNotDisturb)).expect("status"));
    let tray = system.tray.clone();
    wait_system(&mut alice, "status checked", move || {
        tray.menu().is_some_and(|menu| {
            menu.entries().any(|entry| {
                entry.checked && entry.action == TrayAction::Status(Status::DoNotDisturb)
            })
        })
    })
    .await;
    // Shown only when it changes.
    let shown = system.tray.shown();
    alice.send(Intent::OpenSettings);
    alice.wait("settings", |view| view.modal.is_some()).await;
    assert_eq!(system.tray.shown(), shown);
    alice.shutdown().await;
}
