//! Page de réglages à onglets (F61), micro ouvert sur l'onglet audio
//! seulement (F62), menu sur le nom du serveur (F65) et réduction
//! « Avancée » indisponible (F126), « Tester mon micro » (F127). Les
//! journaux (F64, F149) sont dans `about`.

use disvoice_protocol::{Role, ServerMessage};

use super::{Harness, ME, user};
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab};
use crate::app::view::{AudioView, ModalView, ServerMenuItem, SettingsView};
use crate::audio::{MicTestAction, MicTestPhase, NoiseStatus};
use crate::servers::ServerId;

fn page(harness: &Harness) -> SettingsView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => *settings,
        other => panic!("page de réglages attendue, reçu {other:?}"),
    }
}

fn audio(harness: &Harness) -> AudioView {
    match page(harness) {
        SettingsView::Audio(audio) => *audio,
        other => panic!("onglet audio attendu, reçu {other:?}"),
    }
}

/// F61 : la page s'ouvre sans aucun serveur, sur l'onglet audio, et
/// passe d'un onglet à l'autre ; Échap la ferme.
#[test]
fn settings_page_opens_without_a_server() {
    let mut harness = Harness::new();
    assert!(harness.model.slots.is_empty());
    let commands = harness.intent(Intent::OpenSettings);
    assert!(matches!(commands.as_slice(), [Command::ListDevices]));
    assert_eq!(page(&harness).tab(), SettingsTab::Audio);
    for tab in SettingsTab::ALL {
        harness.intent(Intent::ShowSettingsTab(tab));
        assert_eq!(page(&harness).tab(), tab);
    }
    // Les actions d'un autre onglet sont ignorées.
    assert!(harness.intent(Intent::ToggleCues).is_empty());
    assert_eq!(harness.model.prefs.audio.cues, crate::audio::Toggle::On);
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
}

/// F62 : le micro (test et niveau en direct) ne s'ouvre que sur l'onglet
/// audio ; hors du vocal, quitter l'onglet arrête la chaîne audio.
#[test]
fn microphone_opens_on_the_audio_tab_only() {
    let mut harness = Harness::new();
    assert!(harness.model.audio_plan(&harness.states).is_none());
    harness.intent(Intent::OpenSettings);
    assert!(harness.model.wants_level());
    assert!(harness.model.audio_plan(&harness.states).is_some());
    for tab in [
        SettingsTab::Shortcuts,
        SettingsTab::Identity,
        SettingsTab::About,
    ] {
        harness.intent(Intent::ShowSettingsTab(tab));
        assert!(!harness.model.wants_level(), "{tab:?}");
        assert!(
            harness.model.audio_plan(&harness.states).is_none(),
            "{tab:?}"
        );
    }
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    assert!(harness.model.audio_plan(&harness.states).is_some());
}

/// F65 : le menu sur le nom du serveur propose le jeton admin à un membre
/// et l'administration à un admin ; toute autre action le ferme.
#[test]
fn server_menu_follows_the_role() {
    let mut harness = Harness::new();
    harness.intent(Intent::ToggleServerMenu);
    assert!(harness.model.server_menu.is_none());
    harness.connect(1, "Alpha", Role::Member);
    assert_eq!(harness.server_view().menu, None);
    harness.intent(Intent::ToggleServerMenu);
    assert_eq!(
        harness.server_view().menu,
        Some(vec![ServerMenuItem::AdminToken, ServerMenuItem::Remove])
    );
    harness.intent(Intent::ToggleServerMenu);
    assert_eq!(harness.server_view().menu, None);

    harness.intent(Intent::ToggleServerMenu);
    harness.intent(ServerMenuItem::AdminToken.intent(ServerId(1)));
    assert_eq!(harness.server_view().menu, None);
    assert!(matches!(
        harness.view().modal,
        Some(ModalView::AdminToken(_))
    ));
    harness.intent(Intent::Cancel);

    harness.message(
        ServerId(1),
        ServerMessage::RoleChanged {
            user_id: user(ME),
            role: Role::Admin,
        },
    );
    harness.intent(Intent::ToggleServerMenu);
    let menu = harness.server_view().menu.expect("menu ouvert");
    assert_eq!(
        menu,
        [ServerMenuItem::Administration, ServerMenuItem::Remove]
    );
    harness.intent(menu[0].intent(ServerId(1)));
    assert!(matches!(harness.view().modal, Some(ModalView::Admin(_))));
    assert_eq!(harness.server_view().menu, None);
}

/// F126 : « Avancée » indisponible sur cette machine (publié par la chaîne
/// audio) : l'onglet audio le dit, jusqu'à l'arrêt de la chaîne.
#[test]
fn an_unavailable_advanced_level_is_shown() {
    let notice = |harness: &Harness| match page(harness) {
        SettingsView::Audio(audio) => audio.noise_notice,
        other => panic!("onglet audio attendu, reçu {other:?}"),
    };
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    assert_eq!(notice(&harness), None);
    harness
        .model
        .noise_status_changed(NoiseStatus::AdvancedUnavailable);
    let shown = notice(&harness).expect("avertissement");
    assert!(shown.contains("indisponible") && shown.contains("« Standard » est appliqué"));
    harness.model.noise_status_changed(NoiseStatus::AsChosen);
    assert_eq!(notice(&harness), None);
    harness
        .model
        .noise_status_changed(NoiseStatus::AdvancedUnavailable);
    harness.model.audio_stopped();
    assert_eq!(notice(&harness), None);
}

/// F127 : le bouton du test suit l'étape publiée par la chaîne audio.
#[test]
fn the_mic_test_button_follows_the_phase() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let test = audio(&harness).mic_test;
    assert_eq!(test.intent, Intent::StartMicTest);
    assert!(test.hint.contains("20 secondes") && test.hint.contains("Rien n'est envoyé"));
    assert!(matches!(
        harness.intent(Intent::StartMicTest).as_slice(),
        [Command::MicTest(MicTestAction::Start)]
    ));
    harness.model.mic_test_changed(MicTestPhase::Recording);
    assert_eq!(audio(&harness).mic_test.intent, Intent::StopMicTest);
    assert!(matches!(
        harness.intent(Intent::StopMicTest).as_slice(),
        [Command::MicTest(MicTestAction::Stop)]
    ));
    harness.model.mic_test_changed(MicTestPhase::Playing);
    assert!(audio(&harness).mic_test.hint.contains("traitement choisi"));
    harness.model.audio_stopped();
    assert_eq!(audio(&harness).mic_test.intent, Intent::StartMicTest);
}
