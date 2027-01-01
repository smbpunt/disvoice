//! Tests of the interface sounds: waveforms and player.

use super::*;
use crate::audio::FRAME_SAMPLES;
use crate::audio::test_signals::{rising_zero_crossings, rms};

/// Plays a whole sound in 20 ms frames.
fn play(player: &mut CuePlayer) -> Vec<f32> {
    let mut output = Vec::new();
    while player.is_playing() {
        let mut frame = [0.0; FRAME_SAMPLES];
        player.add_to(&mut frame);
        output.extend_from_slice(&frame);
    }
    output
}

#[test]
fn waveforms_are_bounded_short_and_distinct() {
    let (joined, left) = (waveform(CueKind::Joined), waveform(CueKind::Left));
    let mention = waveform(CueKind::Mention);
    for samples in [&joined, &left, &mention] {
        assert_eq!(samples.len(), CUE_SAMPLES);
        assert_eq!(CUE_SAMPLES, 155 * 48);
        assert!(samples.iter().all(|sample| sample.abs() <= PEAK));
        assert!(rms(samples) > 0.15, "{}", rms(samples));
        // No click: the sound starts and ends in silence.
        assert_eq!(samples[0], 0.0);
        assert!(samples[CUE_SAMPLES - 1].abs() < 1e-3);
    }
    // Entry: low then high; exit: the reverse.
    let note = NOTE_MS * PER_MS;
    let low = rising_zero_crossings(&joined[..note]);
    let high = rising_zero_crossings(&joined[CUE_SAMPLES - note..]);
    assert!(low < high, "{low} / {high}");
    assert_eq!(rising_zero_crossings(&left[..note]), high);
    assert_ne!(joined, left);
    // F115: the mention starts where the arrival ends, and goes higher.
    assert_eq!(rising_zero_crossings(&mention[..note]), high);
    let top = rising_zero_crossings(&mention[CUE_SAMPLES - note..]);
    assert!(top > high, "{top} / {high}");
}

/// Waveform of the melody of a sound generated at [`PEAK`], the level
/// of the others: the reference to compare the melodies.
fn at_full_level(kind: CueKind) -> Box<[f32]> {
    melody_at(kind.melody(), PEAK)
}

/// F138, F360: each of the 24 events has its own sound, of the same
/// length, bounded, without click; no two sounds ever resemble each other
/// (clearly audible gap on the generated samples, at the same level).
/// V1.7: "Profile changed by a moderator"; V1.8: "Direct message" and
/// "Message"; V1.10: "Nobody hears you" (F445);
/// V1.12: "Webcam turned on" (F483).
#[test]
fn every_cue_is_distinct_from_every_other() {
    assert_eq!(CueKind::ALL.len(), 24);
    let all: Vec<(CueKind, Box<[f32]>)> = CueKind::ALL
        .into_iter()
        .map(|kind| (kind, at_full_level(kind)))
        .collect();
    for (rank, (kind, samples)) in all.iter().enumerate() {
        assert_eq!(kind.index(), rank, "{kind:?}");
        assert_eq!(samples.len(), CUE_SAMPLES, "{kind:?}");
        assert!(samples.iter().all(|sample| sample.abs() <= PEAK));
        assert!(rms(samples) > 0.12, "{kind:?} : {}", rms(samples));
        assert_eq!(samples[0], 0.0, "{kind:?}");
        assert!(samples[CUE_SAMPLES - 1].abs() < 1e-3, "{kind:?}");
    }
    for (rank, (first, a)) in all.iter().enumerate() {
        for (second, b) in &all[rank + 1..] {
            let difference: Vec<f32> = a.iter().zip(b.iter()).map(|(x, y)| x - y).collect();
            let gap = rms(&difference);
            assert!(gap > 0.1, "{first:?} and {second:?}: gap {gap}");
            assert_ne!(first.melody(), second.melody(), "{first:?} / {second:?}");
        }
    }
}

/// F138: "Headset muted" plays in full when the headset mutes;
/// any other sound in progress goes quiet.
#[test]
fn only_the_deafened_cue_survives_deafening() {
    let mut player = CuePlayer::new(CueVolume::from_percent(100).unwrap());
    player.start(CueKind::Left);
    player.deafen();
    assert!(!player.is_playing());
    player.start(CueKind::Deafened);
    player.deafen();
    let output = play(&mut player);
    assert_eq!(output[..CUE_SAMPLES], waveform(CueKind::Deafened)[..]);
}

/// F360, S3: "Message" is played at half the amplitude of its melody
/// generated at the level of the others, sample for sample; every other
/// sound is that reference itself.
#[test]
fn the_message_cue_is_at_half_amplitude() {
    let message = waveform(CueKind::Message);
    let reference = at_full_level(CueKind::Message);
    let peak = |samples: &[f32]| samples.iter().fold(0.0_f32, |top, s| top.max(s.abs()));
    assert!(peak(&reference) > 0.7 * PEAK, "{}", peak(&reference));
    for (half, whole) in message.iter().zip(reference.iter()) {
        assert!((half - whole * 0.5).abs() < 1e-6, "{half} / {whole}");
    }
    assert!((peak(&message) - peak(&reference) / 2.0).abs() < 1e-6);
    for kind in CueKind::ALL {
        if kind != CueKind::Message {
            assert_eq!(waveform(kind), at_full_level(kind), "{kind:?}");
        }
    }
}

#[test]
fn a_cue_is_played_once_in_full_at_its_volume() {
    let volume = CueVolume::from_percent(40).unwrap();
    let mut player = CuePlayer::new(volume);
    assert!(play(&mut player).is_empty());
    player.start(CueKind::Left);
    let output = play(&mut player);
    let expected = waveform(CueKind::Left);
    assert!(output.len() >= CUE_SAMPLES && output.len() < CUE_SAMPLES + FRAME_SAMPLES);
    for (played, sample) in output.iter().zip(expected.iter()) {
        assert!((played - sample * 0.4).abs() < 1e-6);
    }
    assert!(output[CUE_SAMPLES..].iter().all(|sample| *sample == 0.0));
    assert!(play(&mut player).is_empty());
}
