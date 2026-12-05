//! Réglages audio : seuil et niveau du micro (F20), périphériques (F22),
//! gain, réduction de bruit et annulation d'écho (F23, F126), sons
//! d'interface (F60), mode d'activation et touche de push-to-talk (F99,
//! F100, F103), test du micro (F127), enregistrés à chaque changement.

use super::Harness;
use crate::app::audio_prefs::AudioPrefs;
use crate::app::command::Command;
use crate::app::intent::{Intent, KeyPress, ModifierKey, Modifiers, Slider, Step};
use crate::app::view::{AudioView, DevicesView, ModalView, SettingsView};
use crate::audio::{
    Activation, AudioError, DeviceChoice, DeviceInfo, InputBinding, InputError, KeyName, Level,
    MicTestAction, MicTestPhase, MouseButton, NoiseReduction, Toggle,
};
use crate::input::Shortcuts;

/// Onglet audio de la page de réglages.
fn settings(harness: &Harness) -> AudioView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Audio(audio) => *audio,
            other => panic!("onglet audio attendu, reçu {other:?}"),
        },
        other => panic!("réglages attendus, reçu {other:?}"),
    }
}

fn saved(commands: &[Command]) -> bool {
    matches!(commands, [Command::SaveAudio(_)])
}

fn device(name: &str) -> DeviceInfo {
    DeviceInfo {
        id: format!("id:{name}"),
        name: name.to_owned(),
    }
}

/// F22 : les périphériques sont énumérés à l'ouverture et choisis.
#[test]
fn devices_are_listed_and_chosen() {
    let mut harness = Harness::new();
    let commands = harness.intent(Intent::OpenSettings);
    assert!(matches!(commands.as_slice(), [Command::ListDevices]));
    assert_eq!(settings(&harness).devices, DevicesView::Loading);
    harness
        .model
        .devices_listed(Ok((vec![device("micro")], vec![device("casque")])));
    let DevicesView::Ready { inputs, outputs } = settings(&harness).devices else {
        panic!("périphériques attendus");
    };
    assert_eq!(inputs.len(), 2);
    assert!(inputs[0].selected && inputs[0].choice == DeviceChoice::SystemDefault);
    assert_eq!(outputs[1].name, "casque");

    let micro = DeviceChoice::Device("id:micro".into());
    assert!(saved(&harness.intent(Intent::SelectInput(micro.clone()))));
    assert!(saved(&harness.intent(Intent::SelectOutput(
        DeviceChoice::Device("id:x".into())
    ))));
    let DevicesView::Ready { inputs, outputs } = settings(&harness).devices else {
        panic!("périphériques attendus");
    };
    assert!(inputs[1].selected);
    // Un choix enregistré mais absent reste visible.
    assert!(
        outputs
            .last()
            .is_some_and(|option| option.selected && option.name.contains("absent"))
    );

    // Un périphérique qui ne s'ouvre pas : retour à celui qui marche.
    let commands = harness.model.device_refused(
        DeviceChoice::SystemDefault,
        DeviceChoice::SystemDefault,
        &AudioError::UnknownDevice("id:micro".into()),
    );
    assert!(saved(&commands));
    assert_eq!(harness.model.prefs.audio.input, DeviceChoice::SystemDefault);
    assert!(harness.view().notice.is_some());

    harness
        .model
        .devices_listed(Err(AudioError::Device("pas de carte son".into())));
    assert!(matches!(settings(&harness).devices, DevicesView::Failed(_)));
    harness.intent(Intent::Cancel);
    assert!(harness.view().modal.is_none());
}

/// F20 : seuil réglable et niveau du micro en direct, sur la même échelle.
#[test]
fn threshold_and_live_level() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    assert!(harness.model.wants_level());
    assert_eq!(settings(&harness).threshold.value, "-50 dBFS");
    assert!(saved(
        &harness.intent(Intent::Slide(Slider::Threshold, 500))
    ));
    assert_eq!(harness.model.prefs.audio.threshold.dbfs(), -35.0);
    harness.intent(Intent::Nudge(Slider::Threshold, Step::Up));
    assert_eq!(settings(&harness).threshold.value, "-34 dBFS");
    assert_eq!(settings(&harness).level, None);
    harness.model.set_level(Level::SILENCE);
    let level = settings(&harness).level.expect("niveau");
    assert_eq!(level.permille, 0);
    assert!(!level.above_threshold);
    harness.intent(Intent::Cancel);
    assert!(!harness.model.wants_level());
}

/// F23 et F126 : gain borné, réduction de bruit par niveaux, annulation
/// d'écho on/off.
#[test]
fn gain_and_processing() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::Slide(Slider::Gain, 1000));
    harness.intent(Intent::Nudge(Slider::Gain, Step::Up));
    assert_eq!(harness.model.prefs.audio.gain.db(), 20.0);
    assert_eq!(settings(&harness).gain.value, "+20 dB");
    assert_eq!(settings(&harness).noise_reduction, NoiseReduction::Standard);
    #[cfg(feature = "deepfilter")]
    {
        assert!(saved(
            &harness.intent(Intent::SetNoiseReduction(NoiseReduction::Advanced))
        ));
        assert_eq!(settings(&harness).noise_reduction, NoiseReduction::Advanced);
        assert_eq!(
            harness.model.prefs.audio.noise_reduction,
            NoiseReduction::Advanced
        );
    }
    assert!(saved(
        &harness.intent(Intent::SetNoiseReduction(NoiseReduction::Off))
    ));
    assert!(saved(&harness.intent(Intent::ToggleEchoCancellation)));
    let view = settings(&harness);
    assert!(view.noise_reduction == NoiseReduction::Off && !view.echo_cancellation);
    assert_eq!(harness.model.prefs.audio.echo_cancellation, Toggle::Off);
    // Le volume d'un utilisateur ne se règle pas depuis les réglages.
    let user = super::user(super::BOB);
    assert!(
        harness
            .intent(Intent::Slide(Slider::UserVolume(user), 0))
            .is_empty()
    );
}

/// F60 : case « Sons d'interface » et volume, enregistrés à chaque
/// changement et relus au lancement suivant.
#[test]
fn interface_sounds_are_kept_across_launches() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let view = settings(&harness);
    assert!(view.cues);
    assert_eq!(view.cue_volume.value, "50 %");
    assert!(saved(&harness.intent(Intent::ToggleCues)));
    harness.intent(Intent::Slide(Slider::CueVolume, 1000));
    let commands = harness.intent(Intent::Nudge(Slider::CueVolume, Step::Down));
    let view = settings(&harness);
    assert!(!view.cues);
    assert_eq!(view.cue_volume.value, "90 %");

    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu");
    };
    let dir = tempfile::tempdir().unwrap();
    prefs.save(dir.path()).unwrap();
    let reloaded = AudioPrefs::load(dir.path()).unwrap();
    assert_eq!(reloaded.audio.cues, Toggle::Off);
    assert_eq!(reloaded.audio.cue_volume.percent(), 90);
    // Les réglages relus vont au moteur audio.
    let engine = reloaded.engine_settings(None);
    assert_eq!(
        (engine.cues, engine.cue_volume.percent()),
        (Toggle::Off, 90)
    );
}

fn press(key: &str, modifiers: Modifiers) -> Intent {
    Intent::CaptureKey(KeyPress {
        key: key.to_owned(),
        modifiers,
    })
}

/// F99 : le mode d'activation se choisit et s'enregistre ; activation
/// vocale par défaut.
#[test]
fn the_activation_mode_is_chosen_and_saved() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    assert_eq!(settings(&harness).activation, Activation::Voice);
    assert_eq!(settings(&harness).push_to_talk.hint, None);
    let commands = harness.intent(Intent::SetActivation(Activation::PushToTalk));
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu");
    };
    assert_eq!(prefs.audio.activation, Activation::PushToTalk);
    let view = settings(&harness);
    assert_eq!(view.activation, Activation::PushToTalk);
    assert!(
        view.push_to_talk
            .hint
            .is_some_and(|hint| hint.contains("Choisissez"))
    );
    // Le mode part au moteur audio.
    assert_eq!(
        harness.model.prefs.engine_settings(None).activation,
        Activation::PushToTalk
    );
}

/// F100 : « appuyez sur une touche » : une touche seule ou un bouton de
/// souris ; une combinaison est refusée, Échap annule.
#[test]
fn the_key_is_captured_by_pressing_it() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    // Hors saisie, une touche ne fait rien.
    assert!(harness.intent(press("f13", Modifiers::NONE)).is_empty());
    assert!(!harness.view().captures_input());

    harness.intent(Intent::StartKeyCapture);
    assert!(harness.view().captures_input());
    assert!(
        harness
            .intent(press("a", Modifiers::from_keys([ModifierKey::Control])))
            .is_empty()
    );
    let view = settings(&harness).push_to_talk;
    assert!(view.capturing && view.hint.is_some_and(|hint| hint.contains("Ctrl")));
    assert!(saved(&harness.intent(press("F13", Modifiers::NONE))));
    let view = settings(&harness).push_to_talk;
    assert!(!view.capturing);
    assert_eq!(view.key, "F13");
    assert_eq!(
        harness.model.prefs.push_to_talk,
        Some(InputBinding::Key(KeyName::new("f13").unwrap()))
    );

    harness.intent(Intent::StartKeyCapture);
    assert!(harness.intent(press("escape", Modifiers::NONE)).is_empty());
    assert!(!harness.view().captures_input());
    assert_eq!(settings(&harness).push_to_talk.key, "F13");

    harness.intent(Intent::StartKeyCapture);
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert!(
        harness.view().modal.is_some(),
        "Échap annule d'abord la saisie"
    );
    assert!(!harness.view().captures_input());

    // Maj seule est prise par les raccourcis par défaut, qui l'exigent
    // (F145) ; sans eux, un modificateur seul et une touche AZERTY sont des
    // touches valides.
    harness.intent(Intent::StartKeyCapture);
    assert!(harness.intent(press("shift", Modifiers::NONE)).is_empty());
    assert!(settings(&harness).push_to_talk.capturing);
    harness.intent(Intent::Cancel);
    harness.model.prefs.shortcuts = Shortcuts {
        mic: None,
        deafen: None,
    };
    for (key, label) in [("shift", "Maj"), ("é", "É")] {
        harness.intent(Intent::StartKeyCapture);
        assert!(saved(&harness.intent(press(key, Modifiers::NONE))));
        assert_eq!(settings(&harness).push_to_talk.key, label);
    }

    harness.intent(Intent::StartKeyCapture);
    assert!(saved(&harness.intent(Intent::CaptureMouse(
        MouseButton::Back,
        Modifiers::NONE
    ))));
    assert_eq!(settings(&harness).push_to_talk.key, "Souris : précédent");
}

/// F100 : un modificateur seul est retenu à son relâchement ; Ctrl+A et
/// Ctrl+Maj sont des combinaisons, refusées, et rien n'est enregistré.
#[test]
fn a_lone_modifier_is_kept_on_release_and_chords_are_refused() {
    use ModifierKey::{Control, Shift};
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::StartKeyCapture);
    assert!(
        harness
            .intent(Intent::ModifiersChanged(vec![Control]))
            .is_empty()
    );
    assert!(saved(&harness.intent(Intent::ModifiersChanged(vec![]))));
    assert_eq!(settings(&harness).push_to_talk.key, "Ctrl");

    // Ctrl+A : refus affiché dès l'appui sur A, rien au relâchement.
    harness.intent(Intent::StartKeyCapture);
    harness.intent(Intent::ModifiersChanged(vec![Control]));
    assert!(
        harness
            .intent(press("a", Modifiers::from_keys([ModifierKey::Control])))
            .is_empty()
    );
    let hint = settings(&harness).push_to_talk.hint.expect("refus");
    assert!(hint.contains("Ctrl"), "{hint}");
    assert!(harness.intent(Intent::ModifiersChanged(vec![])).is_empty());

    // Ctrl+Maj, puis Maj relâché, puis Ctrl : rien n'est enregistré.
    for held in [vec![Control], vec![Control, Shift], vec![Control], vec![]] {
        assert!(harness.intent(Intent::ModifiersChanged(held)).is_empty());
    }
    let view = settings(&harness).push_to_talk;
    assert!(view.capturing && view.hint.is_some_and(|hint| hint.contains("Ctrl")));
    assert_eq!(view.key, "Ctrl");
}

/// F103 : la touche n'est suivie qu'en push-to-talk ; un refus de l'écoute
/// est expliqué en une phrase, l'activation vocale reste possible. Saisir
/// de nouveau la même touche fait retenter l'écoute, et l'explication ne
/// disparaît que sur une écoute réussie.
#[test]
fn the_key_is_watched_only_in_push_to_talk_and_a_refusal_is_explained() {
    let mut harness = Harness::new();
    let middle = InputBinding::Mouse(MouseButton::Middle);
    harness.model.prefs.push_to_talk = Some(middle.clone());
    let watched = |harness: &Harness| harness.model.watch_request().expect("raccourcis à suivre");
    assert_eq!(watched(&harness).list.push_to_talk, None);
    harness.model.prefs.audio.activation = Activation::PushToTalk;
    let first = watched(&harness);
    assert_eq!(first.list.push_to_talk, Some(middle.clone()));
    harness.model.input_watched(Err(InputError::Unavailable));
    let notice = harness.view().notice.expect("bandeau");
    assert_eq!(notice.matches("indisponible").count(), 1, "{notice}");
    harness.intent(Intent::OpenSettings);
    let hint = settings(&harness).push_to_talk.hint.expect("explication");
    assert!(
        hint.contains("indisponible") && hint.contains("activation vocale"),
        "{hint}"
    );

    harness.intent(Intent::StartKeyCapture);
    harness.intent(Intent::CaptureMouse(MouseButton::Middle, Modifiers::NONE));
    let retry = watched(&harness);
    assert_eq!(retry.list.push_to_talk, Some(middle));
    assert_ne!(retry, first, "nouvelle tentative");
    assert!(
        settings(&harness).push_to_talk.hint.is_some(),
        "pas encore écoutée"
    );
    harness.model.input_watched(Ok(()));
    assert_eq!(settings(&harness).push_to_talk.hint, None);
}

/// F103 : sans l'autorisation du système, le client explique où la donner
/// et propose d'ouvrir ses réglages ; un système sans écoute ne le propose
/// pas.
#[test]
fn a_missing_permission_offers_the_system_settings() {
    let mut harness = Harness::new();
    harness.model.prefs.push_to_talk = Some(InputBinding::Mouse(MouseButton::Middle));
    harness.model.prefs.audio.activation = Activation::PushToTalk;
    harness.intent(Intent::OpenSettings);
    harness.model.input_watched(Err(InputError::Unavailable));
    assert!(!settings(&harness).push_to_talk.system_settings);
    harness
        .model
        .input_watched(Err(InputError::PermissionDenied));
    let view = settings(&harness).push_to_talk;
    assert!(view.system_settings);
    let hint = view.hint.expect("explication");
    assert!(
        hint.contains("Surveillance des saisies") && hint.contains("activation vocale"),
        "{hint}"
    );
    harness.model.input_watched(Ok(()));
    assert!(!settings(&harness).push_to_talk.system_settings);
}

/// F127 : le bouton du test suit l'étape publiée par la chaîne audio.
#[test]
fn the_mic_test_button_follows_the_phase() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let test = settings(&harness).mic_test;
    assert_eq!(test.intent, Intent::StartMicTest);
    assert!(test.hint.contains("20 secondes") && test.hint.contains("Rien n'est envoyé"));
    assert!(matches!(
        harness.intent(Intent::StartMicTest).as_slice(),
        [Command::MicTest(MicTestAction::Start)]
    ));
    harness.model.mic_test_changed(MicTestPhase::Recording);
    assert_eq!(settings(&harness).mic_test.intent, Intent::StopMicTest);
    assert!(matches!(
        harness.intent(Intent::StopMicTest).as_slice(),
        [Command::MicTest(MicTestAction::Stop)]
    ));
    harness.model.mic_test_changed(MicTestPhase::Playing);
    assert!(
        settings(&harness)
            .mic_test
            .hint
            .contains("traitement choisi")
    );
    harness.model.audio_stopped();
    assert_eq!(settings(&harness).mic_test.intent, Intent::StartMicTest);
}
