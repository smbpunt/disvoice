//! Tests of the kept audio settings (`audio.json`).

use disvoice_protocol::VideoKind;

use super::*;
use crate::app::voice_volume::VoiceVolume;
use crate::audio::{
    Activation, CueVolume, KeyName, MicGain, MouseButton, MuteState, NoiseReduction, Toggle,
};

fn address(text: &str) -> ServerAddress {
    text.parse().unwrap()
}

/// F24: the same identifier does not have the same volume on two servers.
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
    prefs.cues.flip_enabled();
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

/// F154: an unreadable or absurd share window place is
/// forgotten, the audio settings stay; a valid place is read back.
#[test]
fn an_invalid_window_place_keeps_the_audio_settings() {
    let dir = tempfile::tempdir().unwrap();
    let place = |bounds: &str| {
        format!(
            "{{\"audio\":{{\"cue_volume\":70}},\"viewer_windows\":\
             {{\"share\":{{\"screen\":\"a\",\"bounds\":{bounds}}},\"webcam\":\
             {{\"screen\":\"b\",\"bounds\":{{\"x\":1,\"y\":2,\"width\":3,\"height\":4}}}}}}}}"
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
        let places = &prefs.viewer_windows;
        assert_eq!(places.of(VideoKind::Share), None, "{bounds}");
        assert!(places.of(VideoKind::Webcam).is_some(), "{bounds}");
        assert_eq!(prefs.audio.cue_volume.percent(), 70, "{bounds}");
    }
    let valid = r#"{"x":-10,"y":20,"width":800,"height":600}"#;
    std::fs::write(dir.path().join(AUDIO_FILE), place(valid)).unwrap();
    let prefs = AudioPrefs::load(dir.path()).unwrap();
    let kept = prefs.viewer_windows.of(VideoKind::Share);
    let bounds = kept.expect("place read back").bounds;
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

/// F99 and F100: the mode and the key are kept from one launch to
/// the next.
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

/// F432: no priority speaker key by default; the chosen one is kept from one
/// launch to the next.
#[test]
fn the_priority_speaker_key_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut prefs = AudioPrefs::default();
    assert_eq!(prefs.priority_speaker, None);
    prefs.priority_speaker = Some(InputBinding::Mouse(MouseButton::Forward));
    prefs.save(dir.path()).unwrap();
    assert_eq!(AudioPrefs::load(dir.path()).unwrap(), prefs);
}

/// F144: the chosen shortcuts, and a cleared shortcut, are kept
/// from one launch to the next; a file without a shortcut (previous
/// version) takes the system's default values.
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
    assert_eq!(reloaded.shortcuts.deafen, None, "cleared, not put back");
}

/// F146: collapsed by default (file from a previous version
/// included), open or collapsed from one launch to the next.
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

/// F146: an unreadable advanced settings state gives "collapsed", without
/// losing the key, the shortcuts or the volumes of the file.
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
    assert_eq!(reloaded, prefs, "the rest of the file is kept");
}

/// F126 and F128: a file from a previous version (box checked or
/// not) or set to "Advanced" reads back without error; "Advanced" is
/// kept by a client that offers it, "Standard" otherwise.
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

/// F126 and F99: a complete file written by V1.1 reads back
/// in full; the noise reduction box becomes a level, the activation
/// mode is voice activation, no key is chosen.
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
    assert_eq!(audio.cue_volume.percent(), 70);
    assert_eq!(audio.activation, Activation::Voice);
    assert_eq!(prefs.push_to_talk, None);
    assert_eq!(prefs.volume(&server, UserId::new(3).unwrap()).percent(), 40);
}

/// F182: the voices volume is kept from one launch to the next; absent
/// (file from a previous version), unreadable or above 100%, it
/// is 100% without losing the rest of the file.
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

/// F526: the volumes of the music and of the player are apart, 50% at first,
/// then kept from one launch to the next; unreadable or above 100%, 50%,
/// without losing the rest.
#[test]
fn the_playback_volumes_are_kept_after_a_relaunch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(AUDIO_FILE);
    let mut prefs = AudioPrefs::default();
    assert_eq!(prefs.music_volume.percent(), 50);
    assert_eq!(prefs.player_volume.percent(), 50);
    prefs.advanced = Disclosure::Expanded;
    prefs.music_volume = ListenVolume::from_percent(35).unwrap();
    prefs.player_volume = ListenVolume::from_percent(80).unwrap();
    prefs.save(dir.path()).unwrap();
    assert_eq!(AudioPrefs::load(dir.path()).unwrap(), prefs);
    for value in ["101", "-1", r#""fort""#, "null"] {
        let file =
            format!(r#"{{"advanced":"expanded","music_volume":{value},"player_volume":{value}}}"#);
        std::fs::write(&path, file).unwrap();
        let read = AudioPrefs::load(dir.path()).unwrap();
        assert_eq!(read.music_volume.percent(), 50, "{value}");
        assert_eq!(read.player_volume.percent(), 50, "{value}");
        assert_eq!(read.advanced, Disclosure::Expanded, "{value}");
    }
}

/// F526: the volume of `0.14.0-beta.2`, under its old name, meant another
/// level: 50%, without losing the rest, and it is not written back.
#[test]
fn a_music_volume_from_before_starts_again_at_half() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(AUDIO_FILE);
    std::fs::write(&path, r#"{"playback_volume":5,"player_volume":80}"#).unwrap();
    let read = AudioPrefs::load(dir.path()).unwrap();
    assert_eq!(read.music_volume.percent(), 50);
    assert_eq!(read.player_volume.percent(), 80);
    read.save(dir.path()).unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    let written: serde_json::Value = serde_json::from_str(&written).unwrap();
    assert_eq!(written["music_volume"], 50);
    assert!(written.get("playback_volume").is_none());
}
