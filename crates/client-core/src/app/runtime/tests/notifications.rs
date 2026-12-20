//! Notifications end to end (F341, F342, F346, F348), against a real
//! server, the system given by its test notifier: the authorization asked
//! at launch then read again by the tab, a message of a place set to
//! "All" notified with the window behind, the level read back at the
//! next launch, the system's settings opened from the tab; the system's
//! "Do not disturb" mode muting the message sound.

use super::desktop::{launch, launch_at, launch_quiet, post, wait_system};
use super::{Client, channel, server};
use crate::app::intent::{DesktopIntent, Intent, LevelTarget, NotifyIntent, SettingsTab};
use crate::app::view::{AppView, ModalView, SettingsView};
use crate::desktop::fake::FakeQuiet;
use crate::desktop::{Authorization, QuietMode};
use crate::notify::{Level, Target};

fn level_menu(view: &AppView) -> Option<Vec<bool>> {
    let server = match &view.main {
        crate::app::view::MainView::Server(server) => server,
        _ => return None,
    };
    let menu = server.level_menu.as_ref()?;
    Some(menu.options.iter().map(|option| option.selected).collect())
}

fn refused_shown(view: &AppView) -> bool {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match settings.as_ref() {
            SettingsView::Notifications(tab) => tab.open_settings.is_some(),
            _ => false,
        },
        _ => false,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_place_set_to_all_notifies_and_its_level_survives_a_relaunch() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let (mut alice, system) = launch().await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    assert_eq!(system.notifier.asked(), [true], "asked once at launch");
    let view = alice
        .wait("accueil", |view| channel(view, "accueil").is_some())
        .await;
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::SelectChannel(accueil));
    alice.send(Intent::Notify(NotifyIntent::OpenMenu(LevelTarget::Place(
        accueil,
    ))));
    alice.send(Intent::Notify(NotifyIntent::SetLevel(
        LevelTarget::Place(accueil),
        Level::All,
    )));
    alice.send(Intent::Desktop(DesktopIntent::Foreground(false)));
    let view = bob
        .wait("accueil", |view| channel(view, "accueil").is_some())
        .await;
    post(
        &mut bob,
        channel(&view, "accueil").expect("accueil").id,
        "coucou",
    );
    let notifier = system.notifier.clone();
    wait_system(&mut alice, "one notification", move || {
        notifier.shown().len() == 1
    })
    .await;
    let shown = system.notifier.shown().remove(0);
    assert_eq!(shown.title, "bob");
    assert!(shown.subtitle.ends_with("#accueil"), "{}", shown.subtitle);
    assert_eq!(shown.body, "coucou");
    assert_eq!(
        Target::of_key(&shown.key).map(|target| target.place),
        Some(accueil)
    );

    // The tab reads the authorization again; refused, it opens the
    // system's settings.
    alice.send(Intent::OpenSettings);
    alice.send(Intent::ShowSettingsTab(SettingsTab::Notifications));
    let notifier = system.notifier.clone();
    wait_system(&mut alice, "read again", move || {
        notifier.asked() == [true, false]
    })
    .await;
    alice.send(Intent::Notify(NotifyIntent::Authorization(
        Authorization::Denied,
    )));
    alice.wait("refusal shown", refused_shown).await;
    alice.send(Intent::Notify(NotifyIntent::OpenSystemSettings));
    // Closing the page publishes a screen, after the call to the system.
    alice.send(Intent::Cancel);
    let notifier = system.notifier.clone();
    wait_system(&mut alice, "settings opened", move || {
        notifier.settings_opened() == 1
    })
    .await;

    // Relaunched, the level of "accueil" is still "All".
    let Client { app, dir, .. } = alice;
    app.shutdown().await;
    let (mut alice, _system) = launch_at(dir).await;
    let view = alice
        .wait("server back", |view| !view.servers.is_empty())
        .await;
    alice.send(Intent::SelectServer(view.servers[0].id));
    alice.send(Intent::SelectChannel(accueil));
    alice.send(Intent::Notify(NotifyIntent::OpenMenu(LevelTarget::Place(
        accueil,
    ))));
    alice
        .wait("All kept", |view| {
            level_menu(view).is_some_and(|selected| selected == [true, false, false])
        })
        .await;
    alice.shutdown().await;
    bob.shutdown().await;
}

fn quiet_box(view: &AppView) -> Option<(bool, bool)> {
    match &view.modal {
        Some(ModalView::Settings(settings)) => match settings.as_ref() {
            SettingsView::Notifications(tab) => {
                Some((tab.quiet_sounds.on, tab.quiet_sounds.enabled))
            }
            _ => None,
        },
        _ => None,
    }
}

/// F344, F349: the system in "Do not disturb", read by the engine at
/// launch, the message of a place set to "All" still goes to the system
/// but plays no sound (no output opened); the box unticked, the next one
/// plays. The box is enabled, the mode being readable.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_system_quiet_mode_mutes_the_message_sound() {
    let data = tempfile::tempdir().expect("temporary folder");
    let server = server(data.path()).await;
    let quiet = FakeQuiet::new(true);
    quiet.set(QuietMode::Active);
    let dir = tempfile::tempdir().expect("temporary folder");
    let (mut alice, system) = launch_quiet(dir, quiet).await;
    let mut bob = Client::launch().await;
    alice.add_server(&server, "alice").await;
    bob.add_server(&server, "bob").await;
    let view = alice
        .wait("accueil", |view| channel(view, "accueil").is_some())
        .await;
    let accueil = channel(&view, "accueil").expect("accueil").id;
    alice.send(Intent::SelectChannel(accueil));
    alice.send(Intent::Notify(NotifyIntent::OpenMenu(LevelTarget::Place(
        accueil,
    ))));
    alice.send(Intent::Notify(NotifyIntent::SetLevel(
        LevelTarget::Place(accueil),
        Level::All,
    )));
    alice.send(Intent::Desktop(DesktopIntent::Foreground(false)));
    let view = bob
        .wait("accueil", |view| channel(view, "accueil").is_some())
        .await;
    let room = channel(&view, "accueil").expect("accueil").id;
    post(&mut bob, room, "chut");
    let notifier = system.notifier.clone();
    wait_system(&mut alice, "notification handed over", move || {
        notifier.shown().len() == 1
    })
    .await;
    assert!(
        alice.streams.try_recv().is_err(),
        "no output opened for a sound"
    );

    alice.send(Intent::Notify(NotifyIntent::ToggleQuietSounds));
    post(&mut bob, room, "encore");
    let notifier = system.notifier.clone();
    wait_system(&mut alice, "second notification", move || {
        notifier.shown().len() == 2
    })
    .await;
    let _sound = alice.stream().await;
    alice.send(Intent::OpenSettings);
    alice.send(Intent::ShowSettingsTab(SettingsTab::Notifications));
    alice
        .wait("box unticked, enabled", |view| {
            quiet_box(view) == Some((false, true))
        })
        .await;
    alice.shutdown().await;
    bob.shutdown().await;
}
