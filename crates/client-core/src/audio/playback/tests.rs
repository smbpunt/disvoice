//! Tests de la chaîne de réception : voix encodées en Opus, reçues au fil
//! de l'eau, mixées.

use std::sync::Arc;

use disvoice_protocol::Bitrate;

use super::*;
use crate::audio::codec::VoiceEncoder;
use crate::audio::test_signals::{rising_zero_crossings, rms, sine};

const TICK: Duration = Duration::from_millis(20);

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Sons d'interface actifs, au volume par défaut.
fn cues() -> CuePlayer {
    CuePlayer::new(Toggle::On, CueVolume::default())
}

/// Paquets Opus d'un sinus, une seconde.
fn packets(frequency: f32, amplitude: f32) -> Vec<Arc<[u8]>> {
    let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
    sine(frequency, amplitude, 48_000)
        .as_chunks::<FRAME_SAMPLES>()
        .0
        .iter()
        .map(|frame| Arc::from(encoder.encode(frame).unwrap()))
        .collect()
}

/// Chaque locuteur envoie une trame toutes les 20 ms (sauf `skip`) ; rend
/// le mixage d'une seconde.
fn run(
    playback: &mut PlaybackPipeline,
    voices: &[(UserId, Vec<Arc<[u8]>>)],
    skip: Option<usize>,
) -> Vec<f32> {
    let mut output = Vec::new();
    for index in 0..50 {
        let now = TICK * index as u32;
        for (user_id, packets) in voices {
            if skip != Some(index) {
                let frame = IncomingFrame {
                    user_id: *user_id,
                    rtp_time: (1_000 + index as u64) * FRAME_SAMPLES as u64,
                    payload: packets[index].clone(),
                };
                playback.push(frame, now).unwrap();
            }
        }
        output.extend(left(&mut *playback, now));
    }
    output
}

/// Trame jouée à `now` (canal gauche : sans partage, la voix est la même
/// des deux côtés).
fn left(playback: &mut PlaybackPipeline, now: Duration) -> Vec<f32> {
    let voices = *playback.voices(now);
    let stereo = playback.render(&voices, now);
    stereo.iter().step_by(2).copied().collect()
}

fn level_of(volumes: &[(u64, u16)], voice_user: u64) -> f32 {
    let volumes = volumes
        .iter()
        .map(|(id, percent)| (user(*id), UserVolume::from_percent(*percent).unwrap()))
        .collect();
    let mut playback = PlaybackPipeline::new(volumes, MuteState::Open, cues());
    let output = run(
        &mut playback,
        &[(user(voice_user), packets(440.0, 0.2))],
        None,
    );
    rms(&output[9_600..])
}

#[test]
fn received_voice_is_decoded_and_played() {
    let mut playback = PlaybackPipeline::new(BTreeMap::new(), MuteState::Open, cues());
    let output = run(&mut playback, &[(user(1), packets(440.0, 0.4))], None);
    let tail = &output[9_600..];
    assert!(
        (rms(tail) / (0.4 / 2f32.sqrt()) - 1.0).abs() < 0.2,
        "{}",
        rms(tail)
    );
    let crossings = rising_zero_crossings(tail) as i64;
    assert!((crossings - 352).abs() <= 3, "{crossings}");
}

#[test]
fn each_user_has_a_local_volume() {
    let normal = level_of(&[], 1);
    let half = level_of(&[(1, 50)], 1);
    let double = level_of(&[(1, 200)], 1);
    let silenced = level_of(&[(1, 0)], 1);
    // Le volume d'un autre utilisateur ne change rien.
    let other = level_of(&[(2, 0)], 1);
    assert!((half / normal - 0.5).abs() < 0.01, "{half} / {normal}");
    assert!((double / normal - 2.0).abs() < 0.02, "{double} / {normal}");
    assert_eq!(silenced, 0.0);
    assert_eq!(other, normal);

    let mut playback = PlaybackPipeline::new(BTreeMap::new(), MuteState::Open, cues());
    playback.set_volume(user(1), UserVolume::from_percent(0).unwrap());
    let output = run(&mut playback, &[(user(1), packets(440.0, 0.2))], None);
    assert_eq!(rms(&output), 0.0);
}

#[test]
fn several_speakers_are_mixed_without_saturation() {
    let loud = UserVolume::from_percent(200).unwrap();
    let volumes = (1..=3).map(|id| (user(id), loud)).collect();
    let mut playback = PlaybackPipeline::new(volumes, MuteState::Open, cues());
    let voices = [
        (user(1), packets(220.0, 0.9)),
        (user(2), packets(330.0, 0.9)),
        (user(3), packets(550.0, 0.9)),
    ];
    let output = run(&mut playback, &voices, None);
    assert!(output.iter().all(|sample| sample.abs() <= 1.0));
    assert!(rms(&output[9_600..]) > 0.5);
}

/// F58 : un son à plein volume par-dessus des voix fortes ne sature pas.
#[test]
fn a_cue_over_loud_voices_does_not_saturate() {
    let loud = UserVolume::from_percent(200).unwrap();
    let volumes = (1..=2).map(|id| (user(id), loud)).collect();
    let mut playback = PlaybackPipeline::new(volumes, MuteState::Open, cues());
    playback.set_cue_volume(CueVolume::from_percent(100).unwrap());
    let voices = [
        (user(1), packets(220.0, 0.9)),
        (user(2), packets(330.0, 0.9)),
    ];
    playback.play_cue(CueKind::Joined);
    let output = run(&mut playback, &voices, None);
    assert!(!playback.cue_playing());
    assert!(output.iter().all(|sample| sample.abs() <= 1.0));
    assert!(rms(&output[..crate::audio::CUE_SAMPLES]) > 0.3);

    // Seul, le son passe intact : sous le coude du limiteur.
    let mut alone = PlaybackPipeline::new(BTreeMap::new(), MuteState::Open, cues());
    alone.set_cue_volume(CueVolume::from_percent(100).unwrap());
    alone.play_cue(CueKind::Joined);
    let first = left(&mut alone, Duration::ZERO);
    let expected = crate::audio::waveform(CueKind::Joined);
    assert_eq!(first[..], expected[..FRAME_SAMPLES]);
}

#[test]
fn a_lost_frame_is_concealed() {
    let mut playback = PlaybackPipeline::new(BTreeMap::new(), MuteState::Open, cues());
    let output = run(&mut playback, &[(user(1), packets(440.0, 0.4))], Some(25));
    // La trame 25 manque à son tour de lecture : elle est masquée.
    let concealed = &output[25 * FRAME_SAMPLES..26 * FRAME_SAMPLES];
    assert!(rms(concealed) > 0.05, "{}", rms(concealed));
}

#[test]
fn deafened_plays_nothing() {
    let mut playback = PlaybackPipeline::new(BTreeMap::new(), MuteState::Deafened, cues());
    let output = run(&mut playback, &[(user(1), packets(440.0, 0.4))], None);
    assert_eq!(rms(&output), 0.0);
    playback.set_mute(MuteState::MicMuted);
    // Un autre locuteur (le premier rejouerait des horodatages déjà passés).
    let output = run(&mut playback, &[(user(2), packets(440.0, 0.4))], None);
    assert!(rms(&output[9_600..]) > 0.1);
}

/// F137, F138 : « Casque coupé » passe en entier, que la coupure arrive
/// avant ou après lui ; les voix et tout autre son se taisent aussitôt.
#[test]
fn the_deafened_cue_is_played_in_full() {
    for cue_first in [true, false] {
        let mut playback = PlaybackPipeline::new(BTreeMap::new(), MuteState::Open, cues());
        playback.set_cue_volume(CueVolume::from_percent(100).unwrap());
        playback.play_cue(CueKind::Joined);
        if cue_first {
            playback.play_cue(CueKind::Deafened);
            playback.set_mute(MuteState::Deafened);
        } else {
            playback.set_mute(MuteState::Deafened);
            assert!(!playback.cue_playing(), "le son d'arrivée se tait");
            playback.play_cue(CueKind::Deafened);
        }
        let output = run(&mut playback, &[(user(1), packets(440.0, 0.4))], None);
        let expected = crate::audio::waveform(CueKind::Deafened);
        let cue = crate::audio::CUE_SAMPLES;
        assert_eq!(output[..cue], expected[..], "son coupé ({cue_first})");
        assert_eq!(rms(&output[cue..]), 0.0, "voix coupée ({cue_first})");
        // Casque coupé, aucun autre son.
        playback.play_cue(CueKind::Undeafened);
        assert!(!playback.cue_playing());
    }
}

#[test]
fn silent_speakers_are_forgotten() {
    let mut playback = PlaybackPipeline::new(BTreeMap::new(), MuteState::Open, cues());
    run(&mut playback, &[(user(1), packets(440.0, 0.4))], None);
    assert_eq!(playback.speakers.len(), 1);
    playback.voices(Duration::from_secs(11));
    assert!(playback.speakers.is_empty());
}

/// Une voix forte, sans partage, passe une seule fois au limiteur : la
/// trame jouée est celle d'avant le son du partage, la même à gauche et à
/// droite.
#[test]
fn a_loud_voice_alone_is_limited_once() {
    let loud = UserVolume::from_percent(200).unwrap();
    let volumes: BTreeMap<_, _> = [(user(1), loud)].into_iter().collect();
    let mut played = PlaybackPipeline::new(volumes.clone(), MuteState::Open, cues());
    let mut reference = PlaybackPipeline::new(volumes, MuteState::Open, cues());
    let voice = packets(440.0, 0.9);
    let mut compressed = 0;
    for (index, packet) in voice.iter().enumerate().take(20) {
        let now = TICK * index as u32;
        let frame = IncomingFrame {
            user_id: user(1),
            rtp_time: (1_000 + index as u64) * FRAME_SAMPLES as u64,
            payload: packet.clone(),
        };
        played.push(frame.clone(), now).unwrap();
        reference.push(frame, now).unwrap();
        let mut expected = *reference.voices(now);
        compressed += expected.iter().filter(|sample| sample.abs() > 0.8).count();
        limit(&mut expected);
        let voices = *played.voices(now);
        let stereo = played.render(&voices, now);
        for (pair, sample) in stereo.as_chunks::<2>().0.iter().zip(expected) {
            assert_eq!(*pair, [sample, sample]);
        }
    }
    // La voix dépasse bien le coude : le second passage l'aurait changée.
    assert!(compressed > 1_000, "{compressed}");
}
