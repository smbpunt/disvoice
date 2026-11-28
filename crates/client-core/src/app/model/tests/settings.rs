//! Réglages audio : seuil et niveau du micro (F20), périphériques (F22),
//! gain, réduction de bruit et annulation d'écho (F23), sons d'interface
//! (F60), enregistrés à chaque changement.

use super::Harness;
use crate::app::audio_prefs::AudioPrefs;
use crate::app::command::Command;
use crate::app::intent::{Intent, Slider, Step};
use crate::app::view::{AudioView, DevicesView, ModalView, SettingsView};
use crate::audio::{AudioError, DeviceChoice, DeviceInfo, Level, Toggle};

/// Onglet audio de la page de réglages.
fn settings(harness: &Harness) -> AudioView {
    match harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            SettingsView::Audio(audio) => audio,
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

/// F23 : gain borné, réduction de bruit et annulation d'écho on/off.
#[test]
fn gain_and_processing() {
    let mut harness = Harness::new();
    harness.intent(Intent::OpenSettings);
    harness.intent(Intent::Slide(Slider::Gain, 1000));
    harness.intent(Intent::Nudge(Slider::Gain, Step::Up));
    assert_eq!(harness.model.prefs.audio.gain.db(), 20.0);
    assert_eq!(settings(&harness).gain.value, "+20 dB");
    assert!(settings(&harness).noise_suppression);
    assert!(saved(&harness.intent(Intent::ToggleNoiseSuppression)));
    assert!(saved(&harness.intent(Intent::ToggleEchoCancellation)));
    let view = settings(&harness);
    assert!(!view.noise_suppression && !view.echo_cancellation);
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
