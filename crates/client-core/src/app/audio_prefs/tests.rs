//! Tests des réglages audio gardés (`audio.json`).

use super::*;
use crate::app::voice_volume::VoiceVolume;
use crate::audio::{
    Activation, CueVolume, KeyName, MicGain, MouseButton, MuteState, NoiseReduction, Toggle,
};

fn address(text: &str) -> ServerAddress {
    text.parse().unwrap()
}

/// F24 : un même identifiant n'a pas le même volume sur deux serveurs.
#[test]
fn volumes_are_kept_per_server() {
    let (a, b) = (address("a.example.org"), address("b.example.org"));
    let user = UserId::new(7).unwrap();
    let mut prefs = AudioPrefs::default();
    prefs.set_volume(&a, user, UserVolume::from_percent(150).unwrap());
    assert_eq!(prefs.volume(&a, user).percent(), 150);
    assert_eq!(prefs.volume(&b, user), UserVolume::NORMAL);
    assert_eq!(prefs.engine_settings(Some(&b)).user_volumes.len(), 0);
    assert_eq!(prefs.engine_settings(Some(&a)).user_volumes.len(), 1);
    prefs.set_volume(&a, user, UserVolume::NORMAL);
    assert_eq!(prefs, AudioPrefs::default());
}

#[test]
fn saved_then_reloaded() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(AudioPrefs::load(dir.path()).unwrap(), AudioPrefs::default());
    let mut prefs = AudioPrefs::default();
    prefs.audio.gain = MicGain::from_db(4.0).unwrap();
    prefs.audio.noise_reduction = NoiseReduction::Off;
    prefs.audio.activation = Activation::PushToTalk;
    prefs.push_to_talk = Some(InputBinding::Key(KeyName::new("f13").unwrap()));
    prefs.audio.mute = MuteState::MicMuted;
    prefs.audio.cues = Toggle::Off;
    prefs.audio.cue_volume = CueVolume::from_percent(70).unwrap();
    let user = UserId::new(3).unwrap();
    prefs.set_volume(
        &address("a.example.org"),
        user,
        UserVolume::from_percent(40).unwrap(),
    );
    prefs.save(dir.path()).unwrap();
    assert_eq!(AudioPrefs::load(dir.path()).unwrap(), prefs);
}

/// F154 : une place de la fenêtre du partage illisible ou absurde est
/// oubliée, les réglages audio restent ; une place valide est relue.
#[test]
fn an_invalid_window_place_keeps_the_audio_settings() {
    let dir = tempfile::tempdir().unwrap();
    let place = |bounds: &str| {
        format!(
            "{{\"audio\":{{\"cue_volume\":70}},\"viewer_window\":\
             {{\"screen\":\"a\",\"bounds\":{bounds}}}}}"
        )
    };
    for bounds in [
        r#"{"x":0,"y":0,"width":0,"height":5}"#,
        r#"{"x":0,"y":0,"width":-800,"height":600}"#,
        r#"{"x":0,"y":0}"#,
        r#""ailleurs""#,
    ] {
        std::fs::write(dir.path().join(AUDIO_FILE), place(bounds)).unwrap();
        let prefs = AudioPrefs::load(dir.path()).unwrap();
        assert_eq!(prefs.viewer_window, None, "{bounds}");
        assert_eq!(prefs.audio.cue_volume.percent(), 70, "{bounds}");
    }
    let valid = r#"{"x":-10,"y":20,"width":800,"height":600}"#;
    std::fs::write(dir.path().join(AUDIO_FILE), place(valid)).unwrap();
    let prefs = AudioPrefs::load(dir.path()).unwrap();
    let bounds = prefs.viewer_window.expect("place relue").bounds;
    assert_eq!((bounds.x(), bounds.width()), (-10, 800));
}

#[test]
fn invalid_file_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(AUDIO_FILE), "{\"audio\":{\"gain\":99}}").unwrap();
    assert!(matches!(
        AudioPrefs::load(dir.path()),
        Err(AudioPrefsError::Invalid(_))
    ));
}

/// F99 et F100 : le mode et la touche sont conservés d'un lancement à
/// l'autre.
#[test]
fn activation_and_key_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut prefs = AudioPrefs::default();
    assert_eq!(prefs.audio.activation, Activation::Voice);
    assert_eq!(prefs.push_to_talk, None);
    prefs.audio.activation = Activation::PushToTalk;
    prefs.push_to_talk = Some(InputBinding::Mouse(MouseButton::Back));
    prefs.save(dir.path()).unwrap();
    let reloaded = AudioPrefs::load(dir.path()).unwrap();
    assert_eq!(reloaded.audio.activation, Activation::PushToTalk);
    assert_eq!(
        reloaded.push_to_talk,
        Some(InputBinding::Mouse(MouseButton::Back))
    );
}

/// F144 : les raccourcis choisis, et un raccourci effacé, sont gardés
/// d'un lancement à l'autre ; un fichier sans raccourci (version
/// précédente) prend les valeurs par défaut du système.
#[test]
fn shortcuts_survive_a_restart() {
    use crate::input::{ModifierKey, Modifiers, Shortcut, ShortcutAction, Shortcuts};
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(AUDIO_FILE), "{\"push_to_talk\":null}").unwrap();
    assert_eq!(
        AudioPrefs::load(dir.path()).unwrap().shortcuts,
        Shortcuts::default()
    );
    let mut prefs = AudioPrefs::default();
    let chosen = Shortcut::new(
        InputBinding::Mouse(MouseButton::Forward),
        Modifiers::from_keys([ModifierKey::Alt]),
    )
    .unwrap();
    prefs.shortcuts.set(ShortcutAction::ToggleMic, Some(chosen));
    prefs.shortcuts.set(ShortcutAction::ToggleDeafen, None);
    prefs.save(dir.path()).unwrap();
    let reloaded = AudioPrefs::load(dir.path()).unwrap();
    assert_eq!(reloaded.shortcuts, prefs.shortcuts);
    assert_eq!(reloaded.shortcuts.deafen, None, "effacé, pas remis");
}

/// F146 : repliés par défaut (fichier d'une version précédente
/// compris), ouverts ou repliés d'un lancement à l'autre.
#[test]
fn the_advanced_settings_state_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let reloaded = |dir: &tempfile::TempDir| AudioPrefs::load(dir.path()).unwrap().advanced;
    std::fs::write(dir.path().join(AUDIO_FILE), r#"{"audio":{}}"#).unwrap();
    assert_eq!(reloaded(&dir), Disclosure::Collapsed);
    let mut prefs = AudioPrefs::default();
    for expected in [Disclosure::Expanded, Disclosure::Collapsed] {
        prefs.advanced = prefs.advanced.toggled();
        prefs.save(dir.path()).unwrap();
        assert_eq!(reloaded(&dir), expected);
    }
}

/// F146 : un état des réglages avancés illisible vaut « repliés », sans
/// perdre la touche, les raccourcis ni les volumes du fichier.
#[test]
fn an_invalid_advanced_state_keeps_the_other_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut prefs = AudioPrefs {
        push_to_talk: Some(InputBinding::Mouse(MouseButton::Back)),
        advanced: Disclosure::Expanded,
        ..AudioPrefs::default()
    };
    prefs.shortcuts.mic = None;
    prefs.audio.cue_volume = CueVolume::from_percent(70).unwrap();
    let user = UserId::new(2).unwrap();
    let volume = UserVolume::from_percent(40).unwrap();
    prefs.set_volume(&address("a.example:7443"), user, volume);
    prefs.save(dir.path()).unwrap();
    let path = dir.path().join(AUDIO_FILE);
    let mut file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    file["advanced"] = serde_json::json!(3);
    std::fs::write(&path, file.to_string()).unwrap();

    let reloaded = AudioPrefs::load(dir.path()).unwrap();
    assert_eq!(reloaded.advanced, Disclosure::Collapsed);
    prefs.advanced = Disclosure::Collapsed;
    assert_eq!(reloaded, prefs, "le reste du fichier est gardé");
}

/// F126 et F128 : un fichier d'une version précédente (case cochée ou
/// non) ou réglé sur « Avancée » se relit sans erreur ; « Avancée » est
/// gardée par un client qui la propose, « Standard » sinon.
#[test]
fn old_files_and_the_advanced_level_are_taken_over() {
    let dir = tempfile::tempdir().unwrap();
    #[cfg(feature = "deepfilter")]
    let advanced = NoiseReduction::Advanced;
    #[cfg(not(feature = "deepfilter"))]
    let advanced = NoiseReduction::Standard;
    let cases = [
        (
            "{\"audio\":{\"noise_suppression\":\"on\"}}",
            NoiseReduction::Standard,
        ),
        (
            "{\"audio\":{\"noise_suppression\":\"off\"}}",
            NoiseReduction::Off,
        ),
        ("{\"audio\":{\"noise_reduction\":\"advanced\"}}", advanced),
    ];
    for (text, expected) in cases {
        std::fs::write(dir.path().join(AUDIO_FILE), text).unwrap();
        let prefs = AudioPrefs::load(dir.path()).unwrap();
        assert_eq!(prefs.audio.noise_reduction, expected, "{text}");
        assert_eq!(prefs.audio.activation, Activation::Voice);
    }
}

/// F126 et F99 : un fichier complet écrit par la V1.1 se relit en
/// entier ; la case de réduction de bruit devient un niveau, le mode
/// d'activation est l'activation vocale, aucune touche n'est choisie.
#[test]
fn a_complete_v1_1_file_is_taken_over() {
    let server = address("a.example.org");
    let v1_1 = format!(
        r#"{{
  "audio": {{
"input": {{ "type": "device", "id": "CoreAudio:micro" }},
"output": {{ "type": "system_default" }},
"threshold": -42.0,
"gain": 3.5,
"noise_suppression": "off",
"echo_cancellation": "on",
"mute": "mic_muted",
"cues": "off",
"cue_volume": 70,
"user_volumes": {{}}
  }},
  "volumes": {{ "{server}": {{ "3": 40 }} }}
}}"#
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(AUDIO_FILE), v1_1).unwrap();
    let prefs = AudioPrefs::load(dir.path()).unwrap();
    let audio = &prefs.audio;
    assert_eq!(
        audio.input,
        crate::audio::DeviceChoice::Device("CoreAudio:micro".into())
    );
    assert_eq!(audio.output, crate::audio::DeviceChoice::SystemDefault);
    assert_eq!(audio.threshold.dbfs(), -42.0);
    assert_eq!(audio.gain.db(), 3.5);
    assert_eq!(audio.noise_reduction, NoiseReduction::Off);
    assert_eq!(audio.echo_cancellation, Toggle::On);
    assert_eq!(audio.mute, MuteState::MicMuted);
    assert_eq!(audio.cues, Toggle::Off);
    assert_eq!(audio.cue_volume.percent(), 70);
    assert_eq!(audio.activation, Activation::Voice);
    assert_eq!(prefs.push_to_talk, None);
    assert_eq!(prefs.volume(&server, UserId::new(3).unwrap()).percent(), 40);
}

/// F182 : le volume des voix est gardé d'un lancement à l'autre ; absent
/// (fichier d'une version précédente), illisible ou au-delà de 100 %, il
/// vaut 100 % sans perdre le reste du fichier.
#[test]
fn the_voice_volume_is_kept_after_a_relaunch() {
    let dir = tempfile::tempdir().unwrap();
    let mut prefs = AudioPrefs::default();
    assert_eq!(prefs.voice_volume.percent(), 100);
    prefs.voice_volume = VoiceVolume::from_percent(40).unwrap();
    prefs.audio.cue_volume = CueVolume::from_percent(70).unwrap();
    prefs.save(dir.path()).unwrap();
    assert_eq!(AudioPrefs::load(dir.path()).unwrap(), prefs);

    let path = dir.path().join(AUDIO_FILE);
    for invalid in [serde_json::json!(250), serde_json::json!("fort")] {
        let mut file: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        file["voice_volume"] = invalid.clone();
        std::fs::write(&path, file.to_string()).unwrap();
        let reloaded = AudioPrefs::load(dir.path()).unwrap();
        assert_eq!(reloaded.voice_volume.percent(), 100, "{invalid}");
        assert_eq!(reloaded.audio.cue_volume.percent(), 70, "{invalid}");
    }
    std::fs::write(&path, "{\"audio\":{\"cue_volume\":70}}").unwrap();
    assert_eq!(
        AudioPrefs::load(dir.path()).unwrap().voice_volume.percent(),
        100
    );
}
