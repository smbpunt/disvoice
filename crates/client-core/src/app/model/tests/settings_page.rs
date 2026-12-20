//! Tabbed settings page (F61), microphone opened on the audio tab
//! only (F62), menu on the server name (F65) and "Advanced"
//! reduction unavailable (F126), "Test my microphone" (F127). The
//! logs (F64, F149) are in `about`.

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
        other => panic!("settings page expected, got {other:?}"),
    }
}

fn audio(harness: &Harness) -> AudioView {
    match page(harness) {
        SettingsView::Audio(audio) => *audio,
        other => panic!("audio tab expected, got {other:?}"),
    }
}

/// F61: the page opens without any server, on the audio tab, and
/// goes from one tab to another; Esc closes it.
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
    // The actions of another tab are ignored.
    assert!(
        harness
            .intent(Intent::Cues(crate::app::intent::CueIntent::ToggleAll))
            .is_empty()
    );
    assert_eq!(harness.model.prefs.cues.enabled(), crate::audio::Toggle::On);
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
}

/// F62: the microphone (test and live level) only opens on the audio
/// tab; outside voice, leaving the tab stops the audio chain.
#[test]
fn microphone_opens_on_the_audio_tab_only() {
    let mut harness = Harness::new();
    assert!(harness.model.audio_plan(&harness.states).is_none());
    harness.intent(Intent::OpenSettings);
    assert!(harness.model.wants_level());
    assert!(harness.model.audio_plan(&harness.states).is_some());
    for tab in [
        SettingsTab::Shortcuts,
        SettingsTab::Profile,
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

/// F65: the menu on the server name offers the admin token to a member
/// and administration to an admin; any other action closes it.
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
        Some(vec![
            ServerMenuItem::AdminToken,
            ServerMenuItem::Notifications,
            ServerMenuItem::Remove,
        ])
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
        [
            ServerMenuItem::Administration,
            ServerMenuItem::ServerPhoto,
            ServerMenuItem::Notifications,
            ServerMenuItem::Remove,
        ]
    );
    harness.intent(menu[0].intent(ServerId(1)));
    assert!(matches!(harness.view().modal, Some(ModalView::Admin(_))));
    assert_eq!(harness.server_view().menu, None);
}

/// F126: "Advanced" unavailable on this machine (published by the audio
/// chain): the audio tab says so, until the chain stops.
#[test]
fn an_unavailable_advanced_level_is_shown() {
    let notice = |harness: &Harness| match page(harness) {
        SettingsView::Audio(audio) => audio.noise_notice,
        other => panic!("audio tab expected, got {other:?}"),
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

/// F127: the test button follows the step published by the audio chain.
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
