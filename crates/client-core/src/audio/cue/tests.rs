//! Tests des sons d'interface : formes d'onde et lecteur.

use super::*;
use crate::audio::FRAME_SAMPLES;
use crate::audio::test_signals::{rising_zero_crossings, rms};

/// Joue un son entier par trames de 20 ms.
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
        // Sans clic : le son part et finit au silence.
        assert_eq!(samples[0], 0.0);
        assert!(samples[CUE_SAMPLES - 1].abs() < 1e-3);
    }
    // Entrée : grave puis aigu ; sortie : l'inverse.
    let note = NOTE_MS * PER_MS;
    let low = rising_zero_crossings(&joined[..note]);
    let high = rising_zero_crossings(&joined[CUE_SAMPLES - note..]);
    assert!(low < high, "{low} / {high}");
    assert_eq!(rising_zero_crossings(&left[..note]), high);
    assert_ne!(joined, left);
    // F115 : la mention commence là où l'arrivée finit, et monte plus haut.
    assert_eq!(rising_zero_crossings(&mention[..note]), high);
    let top = rising_zero_crossings(&mention[CUE_SAMPLES - note..]);
    assert!(top > high, "{top} / {high}");
}

/// F138 : chaque événement a son propre son, de même longueur, borné,
/// sans clic ; deux sons ne se ressemblent jamais (écart nettement
/// audible sur les échantillons générés).
#[test]
fn every_cue_is_distinct_from_every_other() {
    let all: Vec<(CueKind, Box<[f32]>)> = CueKind::ALL
        .into_iter()
        .map(|kind| (kind, waveform(kind)))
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
            assert!(gap > 0.1, "{first:?} et {second:?} : écart {gap}");
            assert_ne!(first.melody(), second.melody(), "{first:?} / {second:?}");
        }
    }
}

/// F138 : « Casque coupé » passe en entier quand le casque se coupe ;
/// tout autre son en cours se tait.
#[test]
fn only_the_deafened_cue_survives_deafening() {
    let mut player = CuePlayer::new(Toggle::On, CueVolume::from_percent(100).unwrap());
    player.start(CueKind::Left);
    player.deafen();
    assert!(!player.is_playing());
    player.start(CueKind::Deafened);
    player.deafen();
    let output = play(&mut player);
    assert_eq!(output[..CUE_SAMPLES], waveform(CueKind::Deafened)[..]);
}

#[test]
fn a_cue_is_played_once_in_full_at_its_volume() {
    let volume = CueVolume::from_percent(40).unwrap();
    let mut player = CuePlayer::new(Toggle::On, volume);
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

#[test]
fn nothing_is_played_when_cues_are_off() {
    let mut player = CuePlayer::new(Toggle::Off, CueVolume::default());
    player.start(CueKind::Joined);
    assert!(!player.is_playing());
    player.set_enabled(Toggle::On);
    player.start(CueKind::Joined);
    assert!(player.is_playing());
    player.set_enabled(Toggle::Off);
    assert!(!player.is_playing());
}
