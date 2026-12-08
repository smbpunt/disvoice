//! Tests des réglages audio : bornes, sérialisation, reprise des anciens
//! réglages.

use super::*;

#[test]
fn bounded_values_are_checked_at_construction() {
    assert!(MicGain::from_db(20.0).is_ok());
    assert!(MicGain::from_db(20.5).is_err());
    assert!(MicGain::from_db(f32::NAN).is_err());
    assert!(VoiceThreshold::from_dbfs(-70.0).is_ok());
    assert!(VoiceThreshold::from_dbfs(1.0).is_err());
    assert!(UserVolume::from_percent(200).is_ok());
    assert!(UserVolume::from_percent(201).is_err());
    assert!(CueVolume::from_percent(100).is_ok());
    assert!(CueVolume::from_percent(101).is_err());
    assert_eq!(CueVolume::from_percent(25).unwrap().factor(), 0.25);
    assert_eq!(UserVolume::from_percent(50).unwrap().factor(), 0.5);
    assert!((MicGain::from_db(6.0).unwrap().factor() - 1.995).abs() < 0.01);
}

#[test]
fn deafened_also_mutes_the_microphone() {
    assert!(MuteState::Open.transmits() && MuteState::Open.plays());
    assert!(!MuteState::MicMuted.transmits() && MuteState::MicMuted.plays());
    assert!(!MuteState::Deafened.transmits() && !MuteState::Deafened.plays());
}

#[test]
fn settings_round_trip_and_reject_invalid_values() {
    let mut settings = AudioSettings {
        input: DeviceChoice::Device("CoreAudio:micro".into()),
        gain: MicGain::from_db(-3.5).unwrap(),
        noise_reduction: NoiseReduction::Off,
        activation: Activation::PushToTalk,
        mute: MuteState::Deafened,
        cues: Toggle::Off,
        cue_volume: CueVolume::from_percent(80).unwrap(),
        share_volume: UserVolume::from_percent(40).unwrap(),
        ..AudioSettings::default()
    };
    let user = UserId::new(7).unwrap();
    settings
        .user_volumes
        .insert(user, UserVolume::from_percent(150).unwrap());
    let text = serde_json::to_string(&settings).unwrap();
    let back: AudioSettings = serde_json::from_str(&text).unwrap();
    assert_eq!(back, settings);
    assert_eq!(back.user_volume(user).percent(), 150);
    assert_eq!(
        back.user_volume(UserId::new(8).unwrap()),
        UserVolume::NORMAL
    );

    let invalid = text.replace("\"7\":150", "\"7\":250");
    assert_ne!(invalid, text);
    assert!(serde_json::from_str::<AudioSettings>(&invalid).is_err());
    let partial: AudioSettings = serde_json::from_str("{\"mute\":\"mic_muted\"}").unwrap();
    assert_eq!(partial.mute, MuteState::MicMuted);
    assert_eq!(partial.threshold, VoiceThreshold::default());
    assert_eq!(partial.cues, Toggle::On);
    assert_eq!(partial.cue_volume, CueVolume::default());
    assert_eq!(partial.share_volume, UserVolume::NORMAL);
    assert!(serde_json::from_str::<AudioSettings>("{\"cue_volume\":101}").is_err());
}

/// F99 : par défaut, activation vocale ; F126 : par défaut, « Standard ».
#[test]
fn voice_activation_and_standard_noise_reduction_by_default() {
    let settings = AudioSettings::default();
    assert_eq!(settings.activation, Activation::Voice);
    assert_eq!(settings.noise_reduction, NoiseReduction::Standard);
    assert_eq!(
        Activation::ALL.map(Activation::label),
        ["Activation vocale", "Push-to-talk"]
    );
}

fn read(text: &str) -> NoiseReduction {
    serde_json::from_str::<AudioSettings>(text)
        .unwrap()
        .noise_reduction
}

fn labels() -> Vec<&'static str> {
    NoiseReduction::AVAILABLE
        .iter()
        .map(|level| level.label())
        .collect()
}

/// F126 : l'ancien réglage booléen est repris, sans erreur.
#[test]
fn old_noise_settings_are_taken_over() {
    assert_eq!(
        read("{\"noise_suppression\":\"on\"}"),
        NoiseReduction::Standard
    );
    assert_eq!(read("{\"noise_suppression\":\"off\"}"), NoiseReduction::Off);
    assert_eq!(read("{\"noise_reduction\":\"off\"}"), NoiseReduction::Off);
    assert_eq!(read("{}"), NoiseReduction::Standard);
    let written = serde_json::to_string(&AudioSettings::default()).unwrap();
    assert!(
        written.contains("\"noise_reduction\":\"standard\""),
        "{written}"
    );
    assert!(written.contains("\"activation\":\"voice\""), "{written}");
}

/// F126 : avec la feature, trois niveaux ; « Avancée » relue est gardée et
/// réécrite telle quelle ; elle seule porte la mise en garde de latence.
#[cfg(feature = "deepfilter")]
#[test]
fn advanced_is_offered_and_kept_with_the_feature() {
    assert_eq!(labels(), ["Désactivée", "Standard", "Avancée"]);
    let caveats: Vec<_> = NoiseReduction::AVAILABLE
        .iter()
        .filter_map(|level| level.caveat_text(Lang::Fr))
        .collect();
    assert_eq!(caveats.len(), 1);
    assert!(caveats[0].contains("latence"), "{caveats:?}");
    assert_eq!(
        read("{\"noise_reduction\":\"advanced\"}"),
        NoiseReduction::Advanced
    );
    let settings = AudioSettings {
        noise_reduction: NoiseReduction::Advanced,
        ..AudioSettings::default()
    };
    let written = serde_json::to_string(&settings).unwrap();
    assert!(
        written.contains("\"noise_reduction\":\"advanced\""),
        "{written}"
    );
}

/// F128 : sans la feature, « Avancée » n'est pas proposée et un réglage
/// « Avancée » relu retombe sur « Standard », sans erreur.
#[cfg(not(feature = "deepfilter"))]
#[test]
fn advanced_falls_back_to_standard_without_the_feature() {
    assert_eq!(labels(), ["Désactivée", "Standard"]);
    assert!(
        NoiseReduction::AVAILABLE
            .iter()
            .all(|level| level.caveat_text(Lang::Fr).is_none())
    );
    assert_eq!(
        read("{\"noise_reduction\":\"advanced\"}"),
        NoiseReduction::Standard
    );
}
