//! Audio settings: microphone threshold and level (F20), devices (F22),
//! gain, noise reduction and echo cancellation (F23, F126), interface
//! sounds (F60), activation mode and push-to-talk key (F99,
//! F100, F103), microphone test (F127), saved at each change.

use super::{Harness, slide};
use crate::app::audio_prefs::AudioPrefs;
use crate::app::command::Command;
use crate::app::intent::{Intent, KeyPress, ModifierKey, Modifiers, SettingsTab, Slider};
use crate::app::view::{AudioView, DevicesView, ModalView, SettingsView, ShortcutRowView};
use crate::audio::{
    Activation, AudioError, DeviceChoice, DeviceInfo, InputBinding, InputError, KeyName, Level,
    MouseButton, NoiseReduction, Toggle,
};
use crate::input::ShortcutLine;

/// Audio tab of the settings page.
fn settings(harness: &Harness) -> AudioView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Audio(audio) => *audio,
            other => panic!("audio tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
    }
}

/// Push-to-talk row of the "Shortcuts" tab (F142).
fn ptt(harness: &Harness) -> ShortcutRowView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Shortcuts(shortcuts) => shortcuts
                .rows
                .into_iter()
                .find(|row| row.line == ShortcutLine::PushToTalk)
                .expect("push-to-talk row"),
            other => panic!("shortcuts tab expected, got {other:?}"),
        },
        other => panic!("settings expected, got {other:?}"),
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

/// F22: devices are enumerated on opening and chosen.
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
        panic!("devices expected");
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
        panic!("devices expected");
    };
    assert!(inputs[1].selected);
    // A saved but absent choice stays visible.
    assert!(
        outputs
            .last()
            .is_some_and(|option| option.selected && option.name.contains("absent"))
    );

    // A device that does not open: back to the one that works.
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

/// F20: adjustable threshold and live microphone level, on the same scale.
#[test]
fn threshold_and_live_level() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    assert!(harness.model.wants_level());
    assert_eq!(settings(&harness).threshold.value, "-50 dBFS");
    assert!(saved(&harness.click(Slider::Threshold, 500)));
    assert_eq!(harness.model.prefs.audio.threshold.dbfs(), -35.0);
    harness.intent(slide(Slider::Threshold, 514));
    assert_eq!(settings(&harness).threshold.value, "-34 dBFS");
    assert_eq!(settings(&harness).level, None);
    harness.model.set_level(Level::SILENCE);
    let level = settings(&harness).level.expect("niveau");
    assert_eq!(level.permille, 0);
    assert!(!level.above_threshold);
    harness.intent(Intent::Cancel);
    assert!(!harness.model.wants_level());
}

/// F23 and F126: bounded gain, noise reduction by levels, echo
/// cancellation on/off.
#[test]
fn gain_and_processing() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(slide(Slider::Gain, 1000));
    harness.intent(slide(Slider::Gain, 1200));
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
    // A user's volume is not set from the settings.
    let user = super::user(super::BOB);
    assert!(
        harness
            .intent(slide(Slider::UserVolume(user), 0))
            .is_empty()
    );
}

/// F60: "Interface sounds" checkbox and volume, saved at each
/// change and read back at the next launch.
#[test]
fn interface_sounds_are_kept_across_launches() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    let view = settings(&harness);
    assert!(view.cues);
    assert_eq!(view.cue_volume.value, "50 %");
    assert!(saved(
        &harness.intent(Intent::Cues(crate::app::intent::CueIntent::ToggleAll))
    ));
    harness.intent(slide(Slider::CueVolume, 1000));
    let commands = harness.click(Slider::CueVolume, 900);
    let view = settings(&harness);
    assert!(!view.cues);
    assert_eq!(view.cue_volume.value, "90 %");

    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu");
    };
    let dir = tempfile::tempdir().unwrap();
    prefs.save(dir.path()).unwrap();
    let reloaded = AudioPrefs::load(dir.path()).unwrap();
    assert_eq!(reloaded.cues.enabled(), Toggle::Off);
    assert_eq!(reloaded.audio.cue_volume.percent(), 90);
    // The volume read back goes to the audio engine; the checkbox stays
    // with the model's rule.
    let engine = reloaded.engine_settings(None);
    assert_eq!(engine.cue_volume.percent(), 90);
}

fn press(key: &str, modifiers: Modifiers) -> Intent {
    Intent::CaptureKey(KeyPress {
        key: key.to_owned(),
        modifiers,
    })
}

/// F99: the activation mode is chosen and saved; voice
/// activation by default.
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
    // The mode goes to the audio engine.
    assert_eq!(
        harness.model.prefs.engine_settings(None).activation,
        Activation::PushToTalk
    );
}

/// F100: "press a key": a single key or a mouse
/// button; a combination is refused, Esc cancels.
#[test]
fn the_key_is_captured_by_pressing_it() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Shortcuts));
    // Outside input, a key does nothing.
    assert!(harness.intent(press("f13", Modifiers::NONE)).is_empty());
    assert!(!harness.view().captures_input());

    harness.intent(Intent::StartKeyCapture);
    assert!(harness.view().captures_input());
    assert!(
        harness
            .intent(press("a", Modifiers::from_keys([ModifierKey::Control])))
            .is_empty()
    );
    let view = ptt(&harness);
    assert!(view.capturing && view.hint.is_some_and(|hint| hint.contains("Ctrl")));
    assert!(saved(&harness.intent(press("F13", Modifiers::NONE))));
    let view = ptt(&harness);
    assert!(!view.capturing);
    assert_eq!(view.shortcut, "F13");
    assert_eq!(
        harness.model.prefs.push_to_talk,
        Some(InputBinding::Key(KeyName::new("f13").unwrap()))
    );

    harness.intent(Intent::StartKeyCapture);
    assert!(harness.intent(press("escape", Modifiers::NONE)).is_empty());
    assert!(!harness.view().captures_input());
    assert_eq!(ptt(&harness).shortcut, "F13");

    harness.intent(Intent::StartKeyCapture);
    assert!(harness.intent(Intent::Cancel).is_empty());
    assert!(
        harness.view().modal.is_some(),
        "Esc cancels the input first"
    );
    assert!(!harness.view().captures_input());

    // A lone modifier and an AZERTY key are valid keys,
    // even with the default shortcuts, which require Shift (F100, F145).
    for (key, label) in [("shift", "Maj"), ("é", "É")] {
        harness.intent(Intent::StartKeyCapture);
        assert!(saved(&harness.intent(press(key, Modifiers::NONE))));
        assert_eq!(ptt(&harness).shortcut, label);
    }

    harness.intent(Intent::StartKeyCapture);
    assert!(saved(&harness.intent(Intent::CaptureMouse(
        MouseButton::Back,
        Modifiers::NONE
    ))));
    assert_eq!(ptt(&harness).shortcut, "Souris : précédent");
}

/// F100: a lone modifier is retained on its release; Ctrl+A and
/// Ctrl+Shift are combinations, refused, and nothing is saved.
#[test]
fn a_lone_modifier_is_kept_on_release_and_chords_are_refused() {
    use ModifierKey::{Control, Shift};
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Shortcuts));
    harness.intent(Intent::StartKeyCapture);
    assert!(
        harness
            .intent(Intent::ModifiersChanged(vec![Control]))
            .is_empty()
    );
    assert!(saved(&harness.intent(Intent::ModifiersChanged(vec![]))));
    assert_eq!(ptt(&harness).shortcut, "Ctrl");

    // Ctrl+A: refusal displayed as soon as A is pressed, nothing on release.
    harness.intent(Intent::StartKeyCapture);
    harness.intent(Intent::ModifiersChanged(vec![Control]));
    assert!(
        harness
            .intent(press("a", Modifiers::from_keys([ModifierKey::Control])))
            .is_empty()
    );
    let hint = ptt(&harness).hint.expect("refus");
    assert!(hint.contains("Ctrl"), "{hint}");
    assert!(harness.intent(Intent::ModifiersChanged(vec![])).is_empty());

    // Ctrl+Shift, then Shift released, then Ctrl: nothing is saved.
    for held in [vec![Control], vec![Control, Shift], vec![Control], vec![]] {
        assert!(harness.intent(Intent::ModifiersChanged(held)).is_empty());
    }
    let view = ptt(&harness);
    assert!(view.capturing && view.hint.is_some_and(|hint| hint.contains("Ctrl")));
    assert_eq!(view.shortcut, "Ctrl");
}

/// F103: the key is only followed in push-to-talk; a refusal to listen
/// is explained in one sentence, voice activation remains possible. Typing
/// the same key again retries the listening, and the explanation
/// only goes away on a successful listening.
#[test]
fn the_key_is_watched_only_in_push_to_talk_and_a_refusal_is_explained() {
    let mut harness = Harness::new();
    let middle = InputBinding::Mouse(MouseButton::Middle);
    harness.model.prefs.push_to_talk = Some(middle.clone());
    let watched = |harness: &Harness| harness.model.watch_request().expect("shortcuts to follow");
    assert_eq!(watched(&harness).list.push_to_talk, None);
    harness.model.prefs.audio.activation = Activation::PushToTalk;
    let first = watched(&harness);
    assert_eq!(first.list.push_to_talk, Some(middle.clone()));
    harness.model.input_watched(Err(InputError::Unavailable));
    let notice = harness.view().said().map(str::to_owned).expect("bandeau");
    assert_eq!(notice.matches("indisponible").count(), 1, "{notice}");
    harness.intent(Intent::OpenSettings);
    let hint = settings(&harness).push_to_talk.hint.expect("explication");
    assert!(
        hint.contains("indisponible") && hint.contains("activation vocale"),
        "{hint}"
    );

    harness.intent(Intent::ShowSettingsTab(SettingsTab::Shortcuts));
    harness.intent(Intent::StartKeyCapture);
    harness.intent(Intent::CaptureMouse(MouseButton::Middle, Modifiers::NONE));
    let retry = watched(&harness);
    assert_eq!(retry.list.push_to_talk, Some(middle));
    assert_ne!(retry, first, "nouvelle tentative");
    assert_eq!(harness.model.inputs_wanted(false), Some(retry));
    // The audio tab's explanation, while waiting for the result.
    harness.intent(Intent::ShowSettingsTab(SettingsTab::Audio));
    assert!(
        settings(&harness).push_to_talk.hint.is_some(),
        "not listened to yet"
    );
    harness.model.input_watched(Ok(()));
    assert_eq!(settings(&harness).push_to_talk.hint, None);
}

/// F103: without the system's permission, the client explains where to grant it
/// and offers to open its settings; a system without listening does not offer
/// it.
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
