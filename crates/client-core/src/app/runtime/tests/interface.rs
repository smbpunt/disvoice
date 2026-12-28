//! Language and theme at launch (F161, F186): the system language is
//! known before the first message, and the choices of the "Appearance" tab
//! are read back on restart.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::super::{AppConfig, AppHandle, launch_with};
use super::WAIT;
use crate::app::audio_prefs::AUDIO_FILE;
use crate::app::intent::{DesktopIntent, Intent};
use crate::app::interface_prefs::{INTERFACE_FILE, InterfacePrefs, ThemeChoice};
use crate::app::time::TimeZoneChoice;
use crate::app::view::MainView;
use crate::audio::Devices;
use crate::audio::fake_device::FakeDevices;
use crate::i18n::{Lang, LanguageChoice, WelcomeText};
use crate::server_list::{SavedServer, ServerList};
use crate::servers::ManagerOptions;
use disvoice_protocol::{Nickname, Timestamp};
use disvoice_theme::BuiltIn;

/// Launches the engine on this folder, with this system language.
pub(super) async fn launch(dir: &Path, locale: &str) -> AppHandle {
    let (fake, _streams) = FakeDevices::new(&["test"], 48_000, 1);
    let devices = Arc::new(Devices {
        inputs: Box::new(fake.clone()),
        outputs: Box::new(fake),
    });
    let config = AppConfig {
        data_dir: dir.to_path_buf(),
        zone: TimeZoneChoice::Fixed(0),
        manager: ManagerOptions::default(),
        share: None,
        about: crate::app::about::AboutInfo::default(),
        locale: locale.to_owned(),
        appearance: crate::app::interface_prefs::Appearance::Dark,
        idle: Box::new(crate::presence::FakeIdle::unsupported()),
        idle_period: super::super::IDLE_PERIOD,
        desktop: None,
        player: Ok(()),
    };
    launch_with(config, devices, None)
        .await
        .expect("application launch")
}

/// F186, F188: English system and damaged audio settings, the launch
/// banner is in English from the first screen.
#[tokio::test]
async fn the_launch_notice_uses_the_system_language() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    std::fs::write(dir.path().join(AUDIO_FILE), "{ abîmé").expect("damaged file");
    let app = launch(dir.path(), "en-US").await;
    let view = app.views().borrow().clone();
    assert_eq!(view.lang, Lang::En);
    let notice = view.said().expect("audio settings replaced");
    assert!(notice.starts_with("invalid audio settings: "), "{notice}");
    assert!(notice.ends_with(": default settings used"), "{notice}");
    app.shutdown().await;
}

/// F161, F186: "English" and a theme chosen are saved, then
/// read back on restart, on a French system.
#[tokio::test]
async fn language_and_theme_survive_a_restart() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let app = launch(dir.path(), "fr-FR").await;
    assert_eq!(app.views().borrow().lang, Lang::Fr);
    assert!(app.send(Intent::SetLanguage(LanguageChoice::En)));
    assert!(app.send(Intent::SetTheme(ThemeChoice::Light)));
    let saved = |prefs: InterfacePrefs| (prefs.theme, prefs.language);
    let deadline = tokio::time::Instant::now() + WAIT;
    while InterfacePrefs::load(dir.path()).ok().map(saved)
        != Some((ThemeChoice::Light, LanguageChoice::En))
    {
        assert!(tokio::time::Instant::now() < deadline, "settings saved");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    app.shutdown().await;

    let app = launch(dir.path(), "fr-FR").await;
    let view = app.views().borrow().clone();
    assert_eq!(view.lang, Lang::En);
    assert_eq!(*view.theme, BuiltIn::Light.theme().unwrap());
    let [light, dark] = app.system_themes().clone();
    assert_eq!(*light, BuiltIn::Light.theme().unwrap());
    assert_eq!(*dark, BuiltIn::Dark.theme().unwrap());
    app.shutdown().await;
}

/// Last visit read from the folder, once written and at least equal
/// to `after`.
async fn last_visit(dir: &Path, after: Timestamp) -> Timestamp {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let visit = InterfacePrefs::load(dir)
            .ok()
            .and_then(|prefs| prefs.last_visit);
        if let Some(visit) = visit.filter(|visit| *visit >= after) {
            return visit;
        }
        assert!(tokio::time::Instant::now() < deadline, "last visit written");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// F167: the last visit is written at launch, then at closing
/// before the interface quits; the chosen theme is kept with it.
#[tokio::test]
async fn the_last_visit_is_written_at_launch_and_at_closing() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let before = Timestamp(chrono::Utc::now().timestamp_millis());
    let app = launch(dir.path(), "fr-FR").await;
    let launched = last_visit(dir.path(), before).await;
    assert!(launched.0 <= chrono::Utc::now().timestamp_millis());
    assert!(app.send(Intent::SetTheme(ThemeChoice::Dark)));
    let deadline = tokio::time::Instant::now() + WAIT;
    while InterfacePrefs::load(dir.path())
        .ok()
        .map(|prefs| prefs.theme)
        != Some(ThemeChoice::Dark)
    {
        assert!(tokio::time::Instant::now() < deadline, "theme saved");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    app.closing().record_visit().await;
    let prefs = InterfacePrefs::load(dir.path()).expect("readable settings");
    let closed = prefs.last_visit.expect("last visit");
    assert!(closed > launched, "{closed:?} after {launched:?}");
    assert_eq!(prefs.theme, ThemeChoice::Dark);
    app.shutdown().await;
}

/// Folder where an unreachable server is saved: the home is displayed
/// at launch, with its last-visit sentence.
fn with_a_server(dir: &Path) {
    let mut list = ServerList::default();
    list.add(SavedServer {
        address: "127.0.0.1:1".parse().expect("adresse"),
        nickname: Nickname::new("alice").expect("pseudo"),
    });
    list.save(dir).expect("server list");
}

/// Last-visit sentence of the home, once displayed.
fn shown_last_visit(app: &AppHandle) -> Option<String> {
    match &app.views().borrow().main {
        MainView::Home(home) => home.last_visit.clone(),
        MainView::Empty | MainView::Servers(_) | MainView::Offline(_) | MainView::Server(_) => None,
    }
}

/// F167: launch, close, relaunch; the home says the previous closing,
/// seen from that launch, and not the instant that was just written.
#[tokio::test]
async fn the_relaunch_tells_the_previous_visit() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    with_a_server(dir.path());
    let app = launch(dir.path(), "fr-FR").await;
    assert_eq!(shown_last_visit(&app), None, "premier lancement");
    app.closing().record_visit().await;
    app.shutdown().await;
    let closed = InterfacePrefs::load(dir.path())
        .ok()
        .and_then(|prefs| prefs.last_visit)
        .expect("closing saved");
    // The relaunch writes its date only once: in the same millisecond
    // as the closing, it would never exceed it.
    while chrono::Utc::now().timestamp_millis() <= closed.0 {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }

    let app = launch(dir.path(), "fr-FR").await;
    let relaunched = last_visit(dir.path(), Timestamp(closed.0 + 1)).await;
    let visit = crate::app::home::visit::last_visit(closed, relaunched, TimeZoneChoice::Fixed(0))
        .expect("instant affichable");
    let expected = Some(WelcomeText::LastVisit(visit).text(Lang::Fr));
    let deadline = tokio::time::Instant::now() + WAIT;
    while shown_last_visit(&app) != expected {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{:?} instead of {expected:?}",
            shown_last_visit(&app)
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    app.shutdown().await;
}

/// F167, F188: damaged audio settings and `interface.json` impossible to
/// write; the failure to write the date, at launch as at
/// closing, does not clear the banner of the replaced audio settings.
#[tokio::test]
async fn a_failed_visit_write_keeps_the_launch_notice() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    std::fs::write(dir.path().join(AUDIO_FILE), "{ abîmé").expect("damaged file");
    std::fs::create_dir(dir.path().join(INTERFACE_FILE)).expect("folder in its place");
    let app = launch(dir.path(), "en-US").await;
    app.closing().record_visit().await;
    let notice = app.views().borrow().said().map(str::to_owned);
    let notice = notice.expect("audio settings banner");
    assert!(notice.starts_with("invalid audio settings: "), "{notice}");
    app.shutdown().await;
}

/// F559: the engine wakes for the end of a short text, in the foreground, and
/// the text leaves the screen without anything else happening.
#[tokio::test]
async fn a_copied_link_leaves_the_banner_by_itself() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    let app = launch(dir.path(), "fr-FR").await;
    let mut views = app.views();
    let copied = "Lien d'invitation copié. Il ne contient ni mot de passe ni pseudo.";
    app.send(Intent::InviteCopied);
    let shown = views.wait_for(|view| view.said() == Some(copied));
    drop(tokio::time::timeout(WAIT, shown).await.expect("copied"));
    app.send(Intent::Desktop(DesktopIntent::Foreground(true)));
    let gone = views.wait_for(|view| view.said().is_none());
    drop(tokio::time::timeout(WAIT, gone).await.expect("gone"));
    app.shutdown().await;
}
