//! Tabbed settings page (F61), microphone opened on the audio tab
//! only (F62), menu on the server name (F65) and "Advanced"
//! reduction unavailable (F126), "Test my microphone" (F127). The
//! logs (F64, F149) are in `about`.

use disvoice_protocol::{Role, ServerMessage};

use super::{Harness, ME, user};
#[cfg(feature = "deepfilter")]
use crate::app::audio_prefs::AudioPrefs;
use crate::app::command::Command;
use crate::app::intent::{Intent, SettingsTab};
use crate::app::view::{AudioView, ModalView, ServerMenuItem, SettingsView};
use crate::audio::{MicTestAction, MicTestPhase};
#[cfg(feature = "deepfilter")]
use crate::audio::{NoiseReduction, NoiseStatus};
#[cfg(feature = "deepfilter")]
use crate::i18n::LanguageChoice;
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

/// What the audio tab says of an unavailable "Advanced".
#[cfg(feature = "deepfilter")]
const CAUSES: [(NoiseStatus, LanguageChoice, &str); 4] = [
    (
        NoiseStatus::AdvancedTooSlow,
        LanguageChoice::Fr,
        "Avancée s'est arrêtée : votre ordinateur n'arrivait plus à suivre. Standard est \
     utilisé. Fermez des applications, puis cliquez sur Avancée pour réessayer.",
    ),
    (
        NoiseStatus::AdvancedFailed,
        LanguageChoice::Fr,
        "Avancée ne fonctionne pas sur cet ordinateur pour le moment. Standard est \
     utilisé. Cliquez sur Avancée pour réessayer.",
    ),
    (
        NoiseStatus::AdvancedTooSlow,
        LanguageChoice::En,
        "Advanced stopped: your computer could no longer keep up. Standard is used. \
     Close some applications, then click Advanced to try again.",
    ),
    (
        NoiseStatus::AdvancedFailed,
        LanguageChoice::En,
        "Advanced does not work on this computer at the moment. Standard is used. \
     Click Advanced to try again.",
    ),
];

/// F126: "Advanced" unavailable (published by the audio chain): the audio tab
/// shows "Standard" as the active level and says why, in both languages, until
/// the chain stops. The choice itself is kept.
#[cfg(feature = "deepfilter")]
#[test]
fn an_unavailable_advanced_level_shows_standard_and_the_cause() {
    let mut harness = Harness::new();
    harness.intent(Intent::SetNoiseReduction(NoiseReduction::Advanced));
    harness.intent(Intent::OpenSettings);
    let shown = |harness: &Harness| {
        let audio = audio(harness);
        (audio.noise_reduction, audio.noise_notice)
    };
    let as_chosen = (NoiseReduction::Advanced, None);
    assert_eq!(shown(&harness), as_chosen);
    for (status, language, cause) in CAUSES {
        harness.intent(Intent::ShowSettingsTab(SettingsTab::Appearance));
        harness.intent(Intent::SetLanguage(language));
        harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
        harness.model.noise_status_changed(status);
        let expected = (NoiseReduction::Standard, Some(cause.to_owned()));
        assert_eq!(shown(&harness), expected);
        harness.model.noise_status_changed(NoiseStatus::AsChosen);
        assert_eq!(shown(&harness), as_chosen);
    }
    harness
        .model
        .noise_status_changed(NoiseStatus::AdvancedFailed);
    harness.model.audio_stopped();
    assert_eq!(shown(&harness), as_chosen);
}

/// F126: "Advanced" clicked again, though it is still the choice, is tried
/// again; another level chosen instead takes its message away. Saved, the
/// choice is what the next launch asks the audio chain for.
#[cfg(feature = "deepfilter")]
#[test]
fn an_unavailable_advanced_level_stays_chosen_and_is_tried_again() {
    let mut harness = Harness::new();
    let advanced = Intent::SetNoiseReduction(NoiseReduction::Advanced);
    harness.intent(Intent::OpenSettings);
    assert!(matches!(
        harness.intent(advanced.clone()).as_slice(),
        [Command::SaveAudio(_)]
    ));
    harness
        .model
        .noise_status_changed(NoiseStatus::AdvancedTooSlow);
    assert!(matches!(
        harness.intent(advanced).as_slice(),
        [Command::SaveAudio(_), Command::RetryNoiseReduction]
    ));

    let dir = tempfile::tempdir().unwrap();
    harness.model.prefs.save(dir.path()).unwrap();
    let mut relaunched = Harness::new();
    relaunched.model.prefs = AudioPrefs::load(dir.path()).unwrap();
    relaunched.intent(Intent::OpenSettings);
    let plan = relaunched.model.audio_plan(&relaunched.states).unwrap();
    assert_eq!(plan.settings.noise_reduction, NoiseReduction::Advanced);

    harness.intent(Intent::SetNoiseReduction(NoiseReduction::Off));
    let audio = audio(&harness);
    assert_eq!(audio.noise_reduction, NoiseReduction::Off);
    assert_eq!(audio.noise_notice, None);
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
