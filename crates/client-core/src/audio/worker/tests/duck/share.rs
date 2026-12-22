//! The watched share under a priority speaker (F433, F434).

use super::*;
use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder};

/// Share of `id`: the same sine in both ears.
fn share(id: u64, frequency: f32) -> Source {
    let mut encoder = ShareAudioEncoder::new().unwrap();
    let signal = sine_at(frequency, 0.2, FRAMES * FRAME_SAMPLES, SAMPLE_RATE);
    let packets = signal
        .as_chunks::<FRAME_SAMPLES>()
        .0
        .iter()
        .map(|frame| {
            let mut stereo = [0.0; STEREO_FRAME_SAMPLES];
            for (pair, sample) in stereo.as_chunks_mut::<2>().0.iter_mut().zip(frame) {
                pair.fill(*sample);
            }
            Arc::from(encoder.encode(&stereo).unwrap())
        })
        .collect();
    Source {
        user: user(id),
        lane: Lane::Share,
        packets,
        spans: std::iter::once(0..FRAMES).collect(),
    }
}

/// F433: the share of the priority speaker is lowered like any other, in the
/// same fades, while her voice is not.
#[test]
fn the_share_of_the_priority_speaker_is_lowered() {
    let script = |scene: &mut Scene| {
        scene.play_to(500);
        scene.duck(others(70, &[ALICE]));
        scene.play_to(1_000);
        scene.duck(Duck::Off);
        scene.play_to(2_000);
    };
    let sharing = both(&[share(ALICE, 300.0)], script);
    let gains = Gains::of(&sharing);
    gains.assert_level(0..500 * MS, 1.0);
    let low = gains.assert_fade(500, (1.0, 0.3), 100);
    gains.assert_level(low + 10..1_000 * MS, 0.3);
    let full = gains.assert_fade(1_000, (0.3, 1.0), 500);
    gains.assert_level(full + 10..2_000 * MS, 1.0);
    gains.assert_no_step(0.7 / 4_800.0);

    let sources = [share(ALICE, 300.0), Source::voice(ALICE, 500.0)];
    let (lowered, all) = both(&sources, script);
    for index in 0..all.len() {
        let expected = all[index] - (sharing.1[index] - sharing.0[index]);
        assert!((lowered[index] - expected).abs() < 1e-4, "at {index}");
    }
}

/// F436: a share watched meanwhile is lowered from its first sound, and the
/// time without sound counts in its fade.
#[test]
fn a_share_watched_meanwhile_is_born_lowered() {
    let late = Range { start: 50, end: 75 };
    let paused = [Range { start: 0, end: 25 }, late.clone()];
    for (spans, before) in [(vec![late], None), (paused.to_vec(), Some(1.0))] {
        let source = share(CAROL, 300.0).during(&spans);
        let gains = Gains::of(&both(&[source], |scene| {
            scene.play_to(700);
            scene.duck(others(70, &[ALICE]));
            scene.play_to(1_500);
        }));
        if let Some(level) = before {
            gains.assert_level(0..500 * MS, level);
        }
        gains.assert_level(1_000 * MS..1_500 * MS, 0.3);
    }
}

/// F434: I take the key while someone else has the priority: voices and
/// share come back in full.
#[test]
fn nothing_stays_lowered_once_i_have_the_priority() {
    let sources = [share(ALICE, 300.0), Source::voice(CAROL, 500.0)];
    let (lowered, full) = both(&sources, |scene| {
        scene.duck(others(70, &[ALICE]));
        scene.play_to(500);
        scene.duck(Duck::Off);
        scene.play_to(1_500);
    });
    let low = 200 * MS..500 * MS;
    let ratio = rms(&lowered[low.clone()]) / rms(&full[low]);
    assert!((ratio - 0.3).abs() < 0.01, "{ratio}");
    for index in 1_000 * MS + LAG..full.len() {
        assert!((lowered[index] - full[index]).abs() < 1e-5, "at {index}");
    }
}

/// F435: the volume of the share stays on top: at 50 %, it is lowered to
/// 15 %.
#[test]
fn the_volume_of_the_share_still_applies() {
    let settings = AudioSettings {
        share_volume: UserVolume::from_percent(50).unwrap(),
        ..plain_settings()
    };
    let sources = [share(ALICE, 300.0)];
    let lowered = played(settings, &sources, true, |scene| {
        scene.duck(others(70, &[ALICE]));
        scene.play_to(1_000);
    });
    let full = played(plain_settings(), &sources, false, |scene| {
        scene.play_to(1_000);
    });
    Gains::of(&(lowered, full)).assert_level(0..1_000 * MS, 0.15);
}
