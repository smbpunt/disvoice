//! Desktop integration end to end (F350 to F356), against a real server,
//! the system given by its test implementations: the icon and the badge
//! follow the screen, "Quit" from the icon's menu leaves the voice and
//! disconnects (seen by another client), the launch at session start is
//! read and changed outside the engine. The window in the background, a
//! message stays unread on the server (F324).

use std::sync::Arc;

use tempfile::TempDir;

use disvoice_protocol::Status;

use super::presence::status_of;
use super::voice::connected;
use super::{Client, DesktopBackend, WAIT, channel, server};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::desktop::tray_intent;
use crate::app::intent::{DesktopIntent, Field, Intent, SettingsTab};
use crate::app::view::{AppView, ModalView, SettingsView};
use crate::desktop::fake::{
    FakeAutostart, FakeAwake, FakeBadge, FakeMotion, FakeNotifier, FakeQuiet, FakeTray,
};
use crate::desktop::{Badge, LaunchOrigin, MotionPreference, TrayAction, TrayVoice};
use crate::files::transfer::HttpTransport;
use crate::presence::FakeIdle;

/// The fakes, kept by the test to read what the engine showed.
pub(super) struct System {
    tray: FakeTray,
    badge: FakeBadge,
    autostart: FakeAutostart,
    pub(super) notifier: FakeNotifier,
    quiet: FakeQuiet,
    pub(super) awake: FakeAwake,
    motion: FakeMotion,
}

impl System {
    /// The fakes, and what the engine is given of them.
    pub(super) fn new(quiet: FakeQuiet, motion: FakeMotion) -> (Self, DesktopBackend) {
        let system = Self {
            tray: FakeTray::new(true),
            badge: FakeBadge::default(),
            autostart: FakeAutostart::new(true),
            notifier: FakeNotifier::default(),
            quiet,
            awake: FakeAwake::default(),
            motion,
        };
        let backend = DesktopBackend {
            tray: Box::new(system.tray.clone()),
            badge: Box::new(system.badge.clone()),
            autostart: Arc::new(system.autostart.clone()),
            launch: LaunchOrigin::User,
            notifier: Box::new(system.notifier.clone()),
            quiet: Arc::new(system.quiet.clone()),
            awake: Arc::new(system.awake.clone()),
            motion: Arc::new(system.motion.clone()),
        };
        (system, backend)
    }
}

/// A client on a system with the icon and the launch at session start,
/// its window in the foreground.
pub(super) async fn launch() -> (Client, System) {
    let dir = tempfile::tempdir().expect("temporary folder");
    let (client, system) = launch_at(dir).await;
    client.send(Intent::Desktop(DesktopIntent::Foreground(true)));
    (client, system)
}

/// The same on this data folder, the window's state not told yet.
pub(super) async fn launch_at(dir: TempDir) -> (Client, System) {
    launch_quiet(dir, FakeQuiet::new(true)).await
}

/// The same with this "Do not disturb" mode of the system, read as soon
/// as the engine starts.
pub(super) async fn launch_quiet(dir: TempDir, quiet: FakeQuiet) -> (Client, System) {
    launch_on(dir, quiet, FakeMotion::default()).await
}

/// The same with this request for fewer animations too, read before the
/// first screen.
async fn launch_on(dir: TempDir, quiet: FakeQuiet, motion: FakeMotion) -> (Client, System) {
    let (system, backend) = System::new(quiet, motion);
    let idle = Box::new(FakeIdle::unsupported());
    let client = Client::start(
        dir,
        AudioPrefs::default(),
        (None, None),
        Arc::new(HttpTransport::default()),
        (idle, Some(backend)),
    )
    .await;
    (client, system)
}

/// Waits until `done` holds on what the fakes recorded; the engine sets
/// them before it publishes the screen. Not for the registration, set
/// outside the engine task: see `wait_autostart`.
pub(super) async fn wait_system(client: &mut Client, what: &str, done: impl Fn() -> bool) {
    client.wait(what, |_| done()).await;
}

/// Waits until the fake registration is `on`.
async fn wait_autostart(autostart: &FakeAutostart, on: bool, what: &str) {
    if tokio::time::timeout(WAIT, autostart.wait_registered(on))
        .await
        .is_err()
    {
        panic!("expected: {what}");
    }
}

fn autostart_box(view: &AppView) -> Option<(bool, bool)> {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match settings.as_ref() {
            SettingsView::Appearance(view) => {
                Some((view.desktop.autostart.on, view.desktop.autostart.enabled))
            }
            _ => None,
        },
        _ => None,
    }
}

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
    assert_eq!(
        system.tray.look().map(|look| look.voice),
        Some(TrayVoice::OutOfVoice)
    );
    let view = alice
        .wait("salon", |view| channel(view, "salon").is_some())
        .await;
    alice.send(Intent::JoinVoice(
        channel(&view, "salon").expect("salon").id,
    ));
    alice.wait("alice in voice", connected).await;
    let tray = system.tray.clone();
    wait_system(&mut alice, "icon in voice", move || {
        tray.look().map(|look| look.voice) == Some(TrayVoice::InVoice)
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
/// on the badge and the icon; displayed, it goes.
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
    post(&mut bob, accueil, "quelqu'un ?");
    let (badge, tray) = (system.badge.clone(), system.tray.clone());
    wait_system(&mut alice, "dot on the badge and the icon", move || {
        badge.badge() == Some(Badge::Dot) && tray.look().is_some_and(|look| look.dot)
    })
    .await;
    alice.send(Intent::SelectServer(alice.views.borrow().servers[0].id));
    alice.send(Intent::SelectChannel(accueil));
    let (badge, tray) = (system.badge.clone(), system.tray.clone());
    wait_system(&mut alice, "read, no dot", move || {
        badge.badge() == Some(Badge::Nothing) && tray.look().is_some_and(|look| !look.dot)
    })
    .await;
    alice.shutdown().await;
    bob.shutdown().await;
}

/// F324: the window in the background, a message in the room Alice
/// displays stays unread on the server: launched again (still in the
/// background), the client shows it unread; back in the foreground, it is
/// read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_message_stays_unread_with_the_window_in_the_background() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, _system) = launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    let view = alice
        .wait("accueil", |view| channel(view, "accueil").is_some())
        .await;
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::SelectChannel(accueil));
    alice
        .wait("accueil read", |view| {
            channel(view, "accueil").is_some_and(|item| item.selected && item.unread.is_none())
        })
        .await;
    go_behind(&mut alice).await;
    post(&mut bob, accueil, "tu es là ?");
    let unread = |view: &AppView| {
        channel(view, "accueil").is_some_and(|item| item.unread.as_deref() == Some("1"))
    };
    alice.wait("unread while in the background", unread).await;
    let Client { app, dir, .. } = alice;
    app.shutdown().await;

    let (mut alice, _system) = launch_at(dir).await;
    alice.send(Intent::Desktop(DesktopIntent::Foreground(false)));
    let view = alice
        .wait("server back", |view| !view.servers.is_empty())
        .await;
    alice.send(Intent::SelectServer(view.servers[0].id));
    alice.send(Intent::SelectChannel(accueil));
    alice.wait("still unread on the server", unread).await;
    alice.send(Intent::Desktop(DesktopIntent::Foreground(true)));
    alice
        .wait("read in the foreground", |view| {
            channel(view, "accueil").is_some_and(|item| item.selected && item.unread.is_none())
        })
        .await;
    alice.shutdown().await;
    bob.shutdown().await;
}

/// The window goes behind, and the engine knows it. Its actions are handled
/// in order, but a message from the server may pass before those that wait:
/// arrived while the window is still in front, it is read, not notified. A
/// form opened then closed after them shows that they are done.
pub(super) async fn go_behind(client: &mut Client) {
    client.send(Intent::Desktop(DesktopIntent::Foreground(false)));
    client.send(Intent::OpenAddServer);
    client
        .wait("form opened, window behind", |view| view.modal.is_some())
        .await;
    client.send(Intent::Cancel);
    client
        .wait("form closed", |view| view.modal.is_none())
        .await;
}

/// Bob writes `body` in `room`.
pub(super) fn post(bob: &mut Client, room: disvoice_protocol::ChannelId, body: &str) {
    bob.send(Intent::SelectChannel(room));
    bob.send(Intent::Edit(Field::Composer, body.into()));
    bob.send(Intent::SendDraft);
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

/// F355, A4: the box shows the system's registration, read when the tab
/// opens; a click registers the client.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_autostart_box_reads_and_sets_the_system() {
    let (mut alice, system) = launch().await;
    system.autostart.set_by_system(true);
    alice.send(Intent::OpenSettings);
    alice.send(Intent::ShowSettingsTab(SettingsTab::Appearance));
    alice
        .wait("registered", |view| {
            autostart_box(view) == Some((true, true))
        })
        .await;
    alice.send(Intent::Desktop(DesktopIntent::ToggleAutostart));
    alice
        .wait("removed", |view| autostart_box(view) == Some((false, true)))
        .await;
    // The system is set outside the engine, the box already unchecked:
    // no new screen follows, the fake itself is awaited.
    wait_autostart(&system.autostart, false, "removed from the system").await;
    alice.send(Intent::Desktop(DesktopIntent::ToggleAutostart));
    wait_autostart(&system.autostart, true, "registered again").await;
    alice
        .wait("box checked", |view| {
            autostart_box(view) == Some((true, true))
        })
        .await;
    // Three quick clicks: applied in order, the box ends on the system's
    // word.
    for _ in 0..3 {
        alice.send(Intent::Desktop(DesktopIntent::ToggleAutostart));
    }
    alice
        .wait("removed after three clicks", |view| {
            autostart_box(view) == Some((false, true))
        })
        .await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!system.autostart.registered());
    assert_eq!(autostart_box(&alice.views.borrow()), Some((false, true)));
    alice.shutdown().await;
}

/// F497: the system's request for fewer animations is read before the first
/// screen, then each time the window comes back to the foreground, and only
/// then: changed meanwhile, it reaches the screen at the return, both ways.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fewer_animations_are_read_at_launch_and_on_each_return() {
    let dir = tempfile::tempdir().expect("temporary folder");
    let motion = FakeMotion::default();
    motion.set(MotionPreference::Reduced);
    let (mut alice, system) = launch_on(dir, FakeQuiet::new(true), motion).await;
    let foreground = |active| Intent::Desktop(DesktopIntent::Foreground(active));
    let shows = |motion| move |view: &AppView| view.desktop.motion == motion;
    assert!(shows(MotionPreference::Reduced)(&alice.views.borrow()));
    system.motion.set(MotionPreference::Full);
    alice.send(Intent::OpenSettings);
    alice.wait("settings", |view| view.modal.is_some()).await;
    assert!(shows(MotionPreference::Reduced)(&alice.views.borrow()));
    assert_eq!(system.motion.readings(), 1, "at launch");
    alice.send(foreground(true));
    alice
        .wait("animations again", shows(MotionPreference::Full))
        .await;
    // Said again without having left: nothing to read.
    alice.send(foreground(true));
    alice.send(foreground(false));
    system.motion.set(MotionPreference::Reduced);
    alice.send(Intent::ShowSettingsTab(SettingsTab::Appearance));
    alice
        .wait("another tab", |view| autostart_box(view).is_some())
        .await;
    assert_eq!(system.motion.readings(), 2, "once per return");
    assert!(shows(MotionPreference::Full)(&alice.views.borrow()));
    alice.send(foreground(true));
    alice
        .wait("fewer animations", shows(MotionPreference::Reduced))
        .await;
    assert_eq!(system.motion.readings(), 3);
    alice.shutdown().await;
}
