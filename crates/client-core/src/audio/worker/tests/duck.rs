//! Others lowered under a priority speaker (F433 to F438), as the speaker
//! plays them. Each scene is played twice, with and without the priority:
//! the ratio of the two, sample by sample, is the gain applied ([`scene`]).

#[cfg(feature = "share")]
mod music;
mod scene;
#[cfg(feature = "share")]
mod share;

use std::ops::Range;

use scene::*;

use super::*;
use crate::audio::duck::Duck;

/// F436, F437: at 70 %, down to 30 % in 0.1 s, back in 0.5 s, without a step.
#[test]
fn a_voice_fades_to_30_percent_and_back() {
    let gains = Gains::of(&both(&[Source::voice(CAROL, 300.0)], |scene| {
        scene.play_to(500);
        scene.duck(others(70, &[ALICE]));
        scene.play_to(1_000);
        scene.duck(Duck::Off);
        scene.play_to(2_000);
    }));
    gains.assert_level(0..500 * MS, 1.0);
    let low = gains.assert_fade(500, (1.0, 0.3), 100);
    gains.assert_level(low + 10..1_000 * MS, 0.3);
    let full = gains.assert_fade(1_000, (0.3, 1.0), 500);
    gains.assert_level(full + 10..2_000 * MS, 1.0);
    gains.assert_no_step(0.7 / 4_800.0);
}

/// F434: one or two priority speakers are heard in full, while the one who
/// speaks without the key is lowered.
#[test]
fn priority_speakers_are_never_lowered() {
    let (alice, bob) = (Source::voice(ALICE, 300.0), Source::voice(BOB, 500.0));
    let carol = Source::voice(CAROL, 700.0);
    let script = |scene: &mut Scene| {
        scene.duck(others(70, &[ALICE, BOB]));
        scene.play_to(1_000);
    };
    let (lowered, full) = both(&[alice.clone(), bob.clone()], script);
    assert!(rms(&full[9_600..]) > 0.15);
    assert_only_lowered(&lowered, &full, &vec![0.0; full.len()]);

    let (lowered, full) = both(&[alice, bob, carol.clone()], script);
    let (_, carol) = both(&[carol], script);
    assert_only_lowered(&lowered, &full, &carol);
}

/// F434: someone lowered who gets the priority too is in full in 0.1 s.
#[test]
fn a_lowered_voice_that_gets_the_priority_rises_quickly() {
    let gains = Gains::of(&both(&[Source::voice(BOB, 300.0)], |scene| {
        scene.duck(others(100, &[ALICE]));
        scene.play_to(500);
        scene.duck(others(100, &[ALICE, BOB]));
        scene.play_to(1_000);
    }));
    gains.assert_level(0..500 * MS, 0.0);
    let full = gains.assert_fade(500, (0.0, 1.0), 100);
    gains.assert_level(full + 10..1_000 * MS, 1.0);
    gains.assert_no_step(1.0 / 4_800.0);
}

/// F433: another channel, where nobody has the priority: the same identifier
/// is heard in full at once there, not at the level of the old channel.
#[test]
fn the_level_of_a_channel_does_not_follow_to_the_next() {
    let gains = Gains::of(&both(&[Source::voice(CAROL, 300.0)], |scene| {
        scene.duck(others(70, &[ALICE]));
        scene.play_to(500);
        scene.duck(Duck::Off);
        scene.send(Command::ChannelChanged);
        scene.play_to(1_000);
    }));
    gains.assert_level(0..500 * MS, 0.3);
    gains.assert_level(500 * MS + LAG..1_000 * MS, 1.0);
}

/// F433: an interface sound over a lowered voice keeps its level.
#[test]
fn interface_sounds_are_not_lowered() {
    let carol = [Source::voice(CAROL, 300.0)];
    let (lowered, full) = both(&carol, |scene| {
        scene.duck(others(70, &[ALICE]));
        scene.play_to(500);
        scene.send(Command::Cue(CueKind::Joined));
        scene.play_to(1_000);
    });
    let (_, voice) = both(&carol, |scene| scene.play_to(1_000));
    let cue: Vec<f32> = full
        .iter()
        .zip(&voice)
        .map(|(all, one)| all - one)
        .collect();
    assert!(rms(&cue[500 * MS..700 * MS]) > 0.03, "no interface sound");
    assert_only_lowered(&lowered, &full, &voice);
}

/// F433: neither is the microphone test played back.
#[test]
fn the_microphone_test_is_not_lowered() {
    let carol = [Source::voice(CAROL, 300.0)];
    let (lowered, full) = both(&carol, |scene| {
        scene.duck(others(70, &[ALICE]));
        scene.play_to(200);
        scene.send(Command::MicTest(MicTestAction::Start));
        scene.mic = 0.3;
        scene.play_to(800);
        scene.send(Command::MicTest(MicTestAction::Stop));
        scene.mic = 0.0;
        scene.play_to(1_500);
    });
    let (_, voice) = both(&carol, |scene| scene.play_to(1_500));
    let test: Vec<f32> = full
        .iter()
        .zip(&voice)
        .map(|(all, one)| all - one)
        .collect();
    assert!(rms(&test[900 * MS..1_200 * MS]) > 0.1, "no playback");
    assert_only_lowered(&lowered, &full, &voice);
}

/// F436: someone who starts to speak meanwhile is lowered from the first
/// sound.
#[test]
fn a_speaker_who_starts_meanwhile_is_born_lowered() {
    let carol = Source::voice(CAROL, 300.0).during(&[Range {
        start: 50,
        end: 100,
    }]);
    let gains = Gains::of(&both(&[carol], |scene| {
        scene.play_to(960);
        scene.duck(others(70, &[ALICE]));
        scene.play_to(2_000);
    }));
    gains.assert_level(0..2_000 * MS, 0.3);
}

/// F437: nothing changes at 0 %, the others are cut at 100 %.
#[test]
fn the_ends_of_the_scale_leave_or_cut() {
    let play = |percent| {
        both(&[Source::voice(CAROL, 300.0)], |scene| {
            scene.play_to(500);
            scene.duck(others(percent, &[ALICE]));
            scene.play_to(1_000);
        })
    };
    let (lowered, full) = play(0);
    assert_eq!(lowered, full);
    let (lowered, full) = play(100);
    let after = 500 * MS + LAG + 100 * MS;
    assert!(lowered[after..].iter().all(|sample| *sample == 0.0));
    assert!(rms(&full[after..]) > 0.1);
}

/// F435: the local volumes stay on top: Alice, at 0 %, is not heard though
/// she has the priority, and Carol, at 50 %, is lowered to 15 %.
#[test]
fn the_local_volumes_still_apply() {
    let carol = Source::voice(CAROL, 300.0);
    let volume = |percent| UserVolume::from_percent(percent).unwrap();
    let settings = AudioSettings {
        user_volumes: BTreeMap::from([(user(ALICE), volume(0)), (user(CAROL), volume(50))]),
        ..plain_settings()
    };
    let sources = [Source::voice(ALICE, 500.0), carol.clone()];
    let lowered = played(settings, &sources, true, |scene| {
        scene.duck(others(70, &[ALICE]));
        scene.play_to(1_000);
    });
    let full = played(plain_settings(), &[carol], false, |scene| {
        scene.play_to(1_000);
    });
    Gains::of(&(lowered, full)).assert_level(0..1_000 * MS, 0.15);
}

/// F436: the priority ends before the voice is down: it goes back up from
/// where it was.
#[test]
fn a_change_midway_goes_on_from_the_current_level() {
    let mut gains = Gains::of(&both(&[Source::voice(CAROL, 300.0)], |scene| {
        scene.play_to(500);
        scene.duck(others(100, &[ALICE]));
        scene.play_to(540);
        scene.duck(Duck::Off);
        scene.play_to(1_500);
    }));
    gains.assert_no_step(1.0 / 4_800.0);
    let (turn, lowest) = gains
        .0
        .iter()
        .copied()
        .min_by(|one, other| one.1.total_cmp(&other.1))
        .expect("gains");
    assert!((0.4..0.9).contains(&lowest), "{lowest}");
    gains.0.retain(|(index, _)| *index >= turn);
    gains.assert_fade(turn / MS, (lowest, 1.0), 500);
    gains.assert_level(1_100 * MS..1_500 * MS, 1.0);
}

/// F436: the fade goes on while nothing is received, or nothing played
/// (headset muted): the voice comes back at the level already reached.
#[test]
fn the_fade_goes_on_without_frames() {
    let paused = [Range { start: 0, end: 25 }, Range { start: 50, end: 75 }];
    let paused = Source::voice(CAROL, 300.0).during(&paused);
    let gains = Gains::of(&both(&[paused], |scene| {
        scene.play_to(700);
        scene.duck(others(70, &[ALICE]));
        scene.play_to(1_500);
    }));
    gains.assert_level(0..500 * MS, 1.0);
    gains.assert_level(1_000 * MS..1_500 * MS, 0.3);

    let gains = Gains::of(&both(&[Source::voice(CAROL, 300.0)], |scene| {
        scene.play_to(500);
        scene.send(Command::Mute(MuteState::Deafened));
        scene.duck(others(70, &[ALICE]));
        scene.play_to(700);
        scene.send(Command::Mute(MuteState::Open));
        scene.play_to(1_000);
    }));
    gains.assert_level(700 * MS..1_000 * MS, 0.3);
}

/// F438: another attenuation during the priority is heard at once, faded.
#[test]
fn a_change_of_attenuation_fades_too() {
    let gains = Gains::of(&both(&[Source::voice(CAROL, 300.0)], |scene| {
        scene.duck(others(70, &[ALICE]));
        scene.play_to(500);
        scene.duck(others(20, &[ALICE]));
        scene.play_to(1_200);
        scene.duck(others(90, &[ALICE]));
        scene.play_to(1_500);
    }));
    gains.assert_level(0..500 * MS, 0.3);
    let up = gains.assert_fade(500, (0.3, 0.8), 500);
    gains.assert_level(up + 10..1_200 * MS, 0.8);
    let down = gains.assert_fade(1_200, (0.8, 0.1), 100);
    gains.assert_level(down + 10..1_500 * MS, 0.1);
    gains.assert_no_step(0.7 / 4_800.0);
}
