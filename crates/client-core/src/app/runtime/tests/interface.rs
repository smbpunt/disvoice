//! Langue et thème au lancement (F161, F186) : la langue du système est
//! connue avant le premier message, et les choix de l'onglet « Apparence »
//! sont relus à la relance.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::super::{AppConfig, AppHandle, launch_with};
use super::WAIT;
use crate::app::audio_prefs::AUDIO_FILE;
use crate::app::intent::Intent;
use crate::app::interface_prefs::{Appearance, INTERFACE_FILE, InterfacePrefs, ThemeChoice};
use crate::app::time::TimeZoneChoice;
use crate::app::view::MainView;
use crate::audio::Devices;
use crate::audio::fake_device::FakeDevices;
use crate::i18n::{Lang, LanguageChoice, WelcomeText};
use crate::server_list::{SavedServer, ServerList};
use crate::servers::ManagerOptions;
use disvoice_protocol::{Nickname, Timestamp};

/// Lance le moteur sur ce dossier, avec cette langue du système.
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
    };
    launch_with(config, devices, None)
        .await
        .expect("lancement de l'application")
}

/// F186, F188 : système en anglais et réglages audio abîmés, le bandeau
/// du lancement est en anglais dès le premier écran.
#[tokio::test]
async fn the_launch_notice_uses_the_system_language() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    std::fs::write(dir.path().join(AUDIO_FILE), "{ abîmé").expect("fichier abîmé");
    let app = launch(dir.path(), "en-US").await;
    let view = app.views().borrow().clone();
    assert_eq!(view.lang, Lang::En);
    let notice = view.notice.clone().expect("réglages audio remplacés");
    assert!(notice.starts_with("invalid audio settings: "), "{notice}");
    assert!(notice.ends_with(": default settings used"), "{notice}");
    app.shutdown().await;
}

/// F161, F186 : « English » et un thème choisis sont enregistrés, puis
/// relus à la relance, sur un système en français.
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
        assert!(
            tokio::time::Instant::now() < deadline,
            "réglages enregistrés"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    app.shutdown().await;

    let app = launch(dir.path(), "fr-FR").await;
    let view = app.views().borrow().clone();
    assert_eq!(view.lang, Lang::En);
    assert_eq!(view.appearance, Appearance::Light);
    app.shutdown().await;
}

/// Dernière visite lue dans le dossier, une fois écrite et au moins égale
/// à `after`.
async fn last_visit(dir: &Path, after: Timestamp) -> Timestamp {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let visit = InterfacePrefs::load(dir)
            .ok()
            .and_then(|prefs| prefs.last_visit);
        if let Some(visit) = visit.filter(|visit| *visit >= after) {
            return visit;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "dernière visite écrite"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// F167 : la dernière visite est écrite au lancement, puis à la fermeture
/// avant que l'interface ne quitte ; le thème choisi est gardé avec elle.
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
        assert!(tokio::time::Instant::now() < deadline, "thème enregistré");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    app.closing().record_visit().await;
    let prefs = InterfacePrefs::load(dir.path()).expect("réglages lisibles");
    let closed = prefs.last_visit.expect("dernière visite");
    assert!(closed > launched, "{closed:?} après {launched:?}");
    assert_eq!(prefs.theme, ThemeChoice::Dark);
    app.shutdown().await;
}

/// Dossier où un serveur injoignable est enregistré : l'accueil s'affiche
/// au lancement, avec sa phrase de dernier passage.
fn with_a_server(dir: &Path) {
    let mut list = ServerList::default();
    list.add(SavedServer {
        address: "127.0.0.1:1".parse().expect("adresse"),
        nickname: Nickname::new("alice").expect("pseudo"),
    });
    list.save(dir).expect("liste des serveurs");
}

/// Phrase de dernier passage de l'accueil, une fois affiché.
fn shown_last_visit(app: &AppHandle) -> Option<String> {
    match &app.views().borrow().main {
        MainView::Home(home) => home.last_visit.clone(),
        MainView::Empty | MainView::Servers(_) | MainView::Offline(_) | MainView::Server(_) => None,
    }
}

/// F167 : lancer, fermer, relancer ; l'accueil dit la fermeture d'avant,
/// vue depuis ce lancement, et non l'instant qui vient d'être écrit.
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
        .expect("fermeture enregistrée");
    // La relance écrit sa date une seule fois : dans la même milliseconde
    // que la fermeture, elle ne la dépasserait jamais.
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
            "{:?} au lieu de {expected:?}",
            shown_last_visit(&app)
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    app.shutdown().await;
}

/// F167, F188 : réglages audio abîmés et `interface.json` impossible à
/// écrire ; l'échec d'écriture de la date, au lancement comme à la
/// fermeture, n'efface pas le bandeau des réglages audio remplacés.
#[tokio::test]
async fn a_failed_visit_write_keeps_the_launch_notice() {
    let dir = tempfile::tempdir().expect("dossier temporaire");
    std::fs::write(dir.path().join(AUDIO_FILE), "{ abîmé").expect("fichier abîmé");
    std::fs::create_dir(dir.path().join(INTERFACE_FILE)).expect("dossier à sa place");
    let app = launch(dir.path(), "en-US").await;
    app.closing().record_visit().await;
    let notice = app.views().borrow().notice.clone();
    let notice = notice.expect("bandeau des réglages audio");
    assert!(notice.starts_with("invalid audio settings: "), "{notice}");
    app.shutdown().await;
}
