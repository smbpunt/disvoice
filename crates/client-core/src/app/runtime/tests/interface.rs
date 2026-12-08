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
use crate::app::interface_prefs::{Appearance, InterfacePrefs, ThemeChoice};
use crate::app::time::TimeZoneChoice;
use crate::audio::Devices;
use crate::audio::fake_device::FakeDevices;
use crate::i18n::{Lang, LanguageChoice};
use crate::servers::ManagerOptions;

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
    let saved = InterfacePrefs {
        theme: ThemeChoice::Light,
        language: LanguageChoice::En,
    };
    let deadline = tokio::time::Instant::now() + WAIT;
    while InterfacePrefs::load(dir.path()).ok() != Some(saved) {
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
