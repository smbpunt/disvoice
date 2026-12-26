//! The screen kept on while a watched share is in sight (F489), against a
//! real server, on a test screen that records what it is asked.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::UserId;
use disvoice_server::RunningServer;

use super::desktop::System;
use super::share::{participant, share, share_offered, sharing_client, watch};
use super::share_faults::until;
use super::voice::join_salon;
use super::{Client, channel, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::intent::{Intent, ShareIntent, VideoIntent};
use crate::app::model::share_viewer::ViewerPlace;
use crate::app::runtime::ShareBackend;
use crate::app::window_follow::WindowOf;
use crate::desktop::fake::{AwakeCall, FakeAwake, FakeMotion, FakeQuiet};
use crate::desktop::{WindowLook, WindowSeen};
use crate::files::transfer::HttpTransport;
use crate::media::VideoId;
use crate::media::fake_backend::FakeShareSystem;
use crate::presence::FakeIdle;

/// Longer than what a change of a window must last to be followed.
const FOLLOWED: Duration = Duration::from_millis(600);

/// Who watches, on a system with a test screen, in the room.
async fn bob(server: &RunningServer, nickname: &str) -> (Client, FakeAwake) {
    let shares = Arc::new(FakeShareSystem::new(2));
    let shares = ShareBackend {
        picker: Arc::clone(&shares) as _,
        codecs: shares as _,
        cameras: None,
    };
    let (system, desktop) = System::new(FakeQuiet::new(true), FakeMotion::default());
    let idle = Box::new(FakeIdle::unsupported());
    let mut client = Client::start(
        tempfile::tempdir().expect("temporary folder"),
        AudioPrefs::default(),
        (None, Some(shares)),
        Arc::new(HttpTransport::default()),
        (idle, Some(desktop)),
    )
    .await;
    client.add_server(server, nickname).await;
    join_salon(&mut client).await;
    (client, system.awake)
}

/// Waits for the call number `count`: asked, given back, asked again...
/// never twice the same in a row.
async fn calls(awake: &FakeAwake, count: usize, what: &str) {
    until(what, || awake.calls().len() >= count).await;
    let turns = [AwakeCall::Hold, AwakeCall::Release];
    let expected: Vec<_> = turns.into_iter().cycle().take(count).collect();
    assert_eq!(awake.calls(), expected, "{what}");
}

fn video(client: &Client, action: VideoIntent) {
    client.send(Intent::Video(action));
}

fn window(client: &Client, window: WindowOf, seen: WindowSeen) {
    let look = WindowLook {
        seen,
        fullscreen: false,
        overlapped: false,
    };
    video(client, VideoIntent::Window(window, Some(look)));
}

async fn placed(client: &mut Client, place: ViewerPlace) {
    client
        .wait("the share at its place", |view| {
            view.share.viewers.iter().any(|one| one.place == place)
        })
        .await;
}

/// The view says that the share is watched, its picture is there: held once.
async fn watched(client: &mut Client, sharer: UserId, awake: &FakeAwake, count: usize) {
    watch(client, sharer, 1).await;
    calls(awake, count, "asked while watching").await;
}

/// F489: asked once, however the share is shown; given back when a chat takes
/// the place of the call, when the window that shows it is reduced or hidden.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_screen_sleeps_again_once_the_share_is_out_of_sight() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, _) = sharing_client(1).await;
    alice.add_server(&server, "alice").await;
    join_salon(&mut alice).await;
    let (mut bob, awake) = bob(&server, "bob").await;
    let alice_id = participant(&mut bob, "alice").await;
    share(&mut alice).await;
    share_offered(&mut bob, alice_id).await;
    assert_eq!(awake.calls(), [], "offered, not watched");
    watched(&mut bob, alice_id, &awake, 1).await;

    let chat = channel(&bob.views.borrow(), "accueil").expect("accueil").id;
    bob.send(Intent::SelectChannel(chat));
    calls(&awake, 2, "given back behind a chat").await;
    bob.send(Intent::OpenCall);
    calls(&awake, 3, "asked again in the call").await;

    window(&bob, WindowOf::Main, WindowSeen::Reduced);
    calls(&awake, 4, "given back, window reduced").await;
    window(&bob, WindowOf::Main, WindowSeen::Visible);
    calls(&awake, 5, "asked again, window back").await;

    // In a window of its own, then in fullscreen: the same request goes on,
    // Disvoice reduced or not.
    let shown = VideoId::share(alice_id);
    video(&bob, VideoIntent::OpenWindow(shown));
    placed(&mut bob, ViewerPlace::Window).await;
    window(&bob, WindowOf::Main, WindowSeen::Reduced);
    tokio::time::sleep(FOLLOWED).await;
    video(&bob, VideoIntent::ToggleFullscreen(shown));
    bob.wait("fullscreen", |view| {
        view.share.viewers.iter().any(|one| one.place.fullscreen())
    })
    .await;
    video(&bob, VideoIntent::ExitFullscreen(shown));
    placed(&mut bob, ViewerPlace::Window).await;
    calls(&awake, 5, "asked once").await;
    window(&bob, WindowOf::Separate(shown), WindowSeen::Reduced);
    calls(&awake, 6, "given back, its own window reduced").await;

    for client in [alice, bob] {
        client.shutdown().await;
    }
    assert_eq!(awake.calls().len(), 6, "nothing left to give back");
    server.shutdown().await;
}

/// F489: given back when I stop watching, when the share stops, when I leave
/// the room.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_screen_sleeps_again_once_nothing_is_watched() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, _) = sharing_client(1).await;
    alice.add_server(&server, "alice").await;
    join_salon(&mut alice).await;
    let (mut bob, awake) = bob(&server, "bob").await;
    let alice_id = participant(&mut bob, "alice").await;
    share(&mut alice).await;
    watched(&mut bob, alice_id, &awake, 1).await;

    video(&bob, VideoIntent::StopWatching(VideoId::share(alice_id)));
    calls(&awake, 2, "given back, no longer watched").await;
    watched(&mut bob, alice_id, &awake, 3).await;

    alice.send(Intent::Share(ShareIntent::Stop));
    calls(&awake, 4, "given back, share stopped").await;
    alice
        .wait("share over", |view| view.share.sending.is_none())
        .await;
    share(&mut alice).await;
    watched(&mut bob, alice_id, &awake, 5).await;

    bob.send(Intent::LeaveVoice);
    calls(&awake, 6, "given back, room left").await;

    for client in [alice, bob] {
        client.shutdown().await;
    }
    server.shutdown().await;
}

/// F489: given back when the application closes, by "Quit" or with the
/// interface gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_screen_sleeps_again_once_the_application_is_closed() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, _) = sharing_client(1).await;
    alice.add_server(&server, "alice").await;
    join_salon(&mut alice).await;
    share(&mut alice).await;
    for (nickname, quits) in [("bob", true), ("carole", false)] {
        let (mut bob, awake) = bob(&server, nickname).await;
        let alice_id = participant(&mut bob, "alice").await;
        watched(&mut bob, alice_id, &awake, 1).await;
        if quits {
            bob.send(Intent::Quit);
            bob.wait("told to end", |view| view.desktop.quit).await;
            assert_eq!(awake.calls().len(), 2, "before the interface ends");
        }
        bob.shutdown().await;
        calls(&awake, 2, "given back, application closed").await;
    }
    alice.shutdown().await;
    server.shutdown().await;
}
