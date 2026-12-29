//! The music of the channel under a priority speaker (F433, F526).

use super::*;
use crate::audio::ListenVolume;
use crate::audio::MUSIC_FULL_LEVEL;
use crate::audio::test_signals::stereo_packets;

/// Amplitude of the music.
const LOUD: f32 = 0.4;

/// The music: the same sine in both ears.
fn music(frequency: f32) -> Source {
    let signal = sine_at(frequency, LOUD, FRAMES * FRAME_SAMPLES, SAMPLE_RATE);
    Source {
        user: user(CAROL),
        lane: Lane::Music,
        packets: stereo_packets(&signal, &signal),
        spans: std::iter::once(0..FRAMES).collect(),
    }
}

fn volume(percent: u16) -> Command {
    Command::MusicVolume(ListenVolume::from_percent(percent).unwrap())
}

/// F433: down to 30% in 0.1 s and back in 0.5 s, once and not twice, whatever
/// my volume; the priority speaker herself is heard in full over it.
#[test]
fn the_music_is_lowered_once_and_the_priority_speaker_is_not() {
    let script = |scene: &mut Scene| {
        scene.send(volume(60));
        scene.play_to(500);
        scene.duck(others(70, &[ALICE]));
        scene.play_to(1_000);
        scene.duck(Duck::Off);
        scene.play_to(2_000);
    };
    let alone = both(&[music(300.0)], script);
    let gains = Gains::of(&alone);
    gains.assert_level(0..500 * MS, 1.0);
    let low = gains.assert_fade(500, (1.0, 0.3), 100);
    gains.assert_level(low + 10..1_000 * MS, 0.3);
    let full = gains.assert_fade(1_000, (0.3, 1.0), 500);
    gains.assert_level(full + 10..2_000 * MS, 1.0);
    gains.assert_no_step(0.7 / 4_800.0);

    let (lowered, all) = both(&[music(300.0), Source::voice(ALICE, 500.0)], script);
    let heard = LOUD * MUSIC_FULL_LEVEL * 0.6;
    for index in 0..all.len() {
        let expected = all[index] - (alone.1[index] - alone.0[index]);
        let gap = (lowered[index] - expected).abs();
        assert!(gap < 1e-3 * heard, "{gap} at {index}");
    }
}

/// F435: my volume stays on top: at 50%, the music is lowered to 15%.
#[test]
fn my_volume_of_the_music_still_applies() {
    let play = |percent, lowering| {
        played(plain_settings(), &[music(300.0)], lowering, |scene| {
            scene.send(volume(percent));
            scene.duck(others(70, &[ALICE]));
            scene.play_to(1_000);
        })
    };
    let gains = Gains::of(&(play(50, true), play(100, false)));
    // The first frame rises from nothing.
    gains.assert_level(200 * MS..1_000 * MS, 0.15);
}
