//! The music of the channel (F526, F544) through the audio thread: stereo,
//! volume, headset, change of channel, and with everything else at once.

use super::*;
use crate::audio::ListenVolume;
use crate::audio::MUSIC_FULL_LEVEL;
use crate::audio::test_signals::{amplitude_at, near, stereo_packets};

/// Tones of the music, in the left ear and in the right.
const LEFT_HZ: f32 = 400.0;
const RIGHT_HZ: f32 = 1_000.0;

/// Amplitude of the pieces, and their level once heard, at 100%.
const LOUD: f32 = 0.4;
const HEARD: f32 = LOUD * MUSIC_FULL_LEVEL;

/// Samples skipped before a level is measured: the lead of the buffer, the
/// queue of the speaker and the start of the decoder.
const SETTLED: usize = 24_000;

fn volume(percent: u16) -> Command {
    Command::MusicVolume(ListenVolume::from_percent(percent).unwrap())
}

/// One second of music.
fn piece(left: f32, right: f32, amplitude: f32) -> Vec<Arc<[u8]>> {
    let ear = |frequency| sine_at(frequency, amplitude, 48_000, SAMPLE_RATE);
    stereo_packets(&ear(left), &ear(right))
}

fn frame(index: usize, packet: &Arc<[u8]>) -> MusicFrame {
    MusicFrame {
        rtp_time: (index * FRAME_SAMPLES) as u64,
        payload: Arc::clone(packet),
    }
}

fn play(rig: &mut Rig, first: usize, packets: &[Arc<[u8]>]) {
    for (index, packet) in packets.iter().enumerate() {
        let frame = frame(first + index, packet);
        rig.music.try_send(frame).unwrap();
        rig.tick(&[0.0; 480]);
        rig.tick(&[0.0; 480]);
    }
}

/// Left and right levels of the two tones since the last call, once settled.
fn levels(rig: &mut Rig) -> [f32; 4] {
    let (left, right) = (
        std::mem::take(&mut rig.played),
        std::mem::take(&mut rig.played_right),
    );
    let ears = [
        (&left, LEFT_HZ),
        (&left, RIGHT_HZ),
        (&right, LEFT_HZ),
        (&right, RIGHT_HZ),
    ];
    ears.map(|(ear, tone)| amplitude_at(&ear[SETTLED..], tone))
}

fn assert_levels(found: [f32; 4], expected: [f32; 4]) {
    for (level, expected) in found.iter().zip(expected) {
        assert!(
            near(*level, expected, HEARD, 0.03),
            "{found:?}, not {expected}"
        );
    }
}

/// F526: both ears, at my volume of the music and no other, and nothing with the
/// headset muted. Nothing of it goes out by the microphone, nobody speaks.
#[test]
fn the_music_is_played_in_stereo_at_its_own_volume_and_cut_when_deafened() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
    let packets = piece(LEFT_HZ, RIGHT_HZ, LOUD);
    // Half, before any volume is chosen.
    play(&mut rig, 0, &packets);
    assert_levels(levels(&mut rig), [HEARD / 2.0, 0.0, 0.0, HEARD / 2.0]);

    rig.commands.send(volume(100)).unwrap();
    let voices = BTreeMap::from([(user(1), UserVolume::from_percent(0).unwrap())]);
    rig.commands.send(Command::Volumes(voices)).unwrap();
    play(&mut rig, 50, &packets);
    assert_levels(levels(&mut rig), [HEARD, 0.0, 0.0, HEARD]);

    rig.commands
        .send(Command::Mute(MuteState::Deafened))
        .unwrap();
    play(&mut rig, 100, &packets);
    assert_eq!(levels(&mut rig), [0.0; 4]);

    rig.commands.send(Command::Mute(MuteState::Open)).unwrap();
    play(&mut rig, 150, &packets);
    assert_levels(levels(&mut rig), [HEARD, 0.0, 0.0, HEARD]);
    assert!(rig.sent().is_empty());
    assert_eq!(*rig.speaking.borrow(), SpeakingState::Silent);
}

/// Another channel: its music alone is heard, from its first frame, even while
/// frames of the old one still wait; a channel without music is silent.
#[test]
fn a_change_of_channel_changes_the_music() {
    let pieces = [LEFT_HZ, RIGHT_HZ].map(|tone| piece(tone, tone, LOUD));
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
    rig.commands.send(volume(100)).unwrap();
    let mut time = 0;
    // From one to the other, then back.
    for (here, expected) in [(0, [HEARD, 0.0]), (1, [0.0, HEARD]), (0, [HEARD, 0.0])] {
        play(&mut rig, time, &pieces[here]);
        assert_levels(
            levels(&mut rig),
            [expected[0], expected[1], expected[0], expected[1]],
        );
        // As much as the lead still comes from the channel left.
        for (index, packet) in pieces[here].iter().enumerate().take(8) {
            rig.music
                .try_send(frame(time + 50 + index, packet))
                .unwrap();
        }
        rig.commands.send(Command::ChannelChanged).unwrap();
        for _ in 0..50 {
            rig.tick(&[0.0; 480]);
        }
        // What the speaker already had, the frame that fades out.
        assert_eq!(rms(&rig.played[4_800..]), 0.0, "from channel {here}");
        rig.played.clear();
        rig.played_right.clear();
        time += 60;
    }
}

/// F526: a voice keeps, sample for sample and at the same instant, what it is
/// without the music; mine goes out in the same frames, at the same steps.
///
/// Without echo cancellation: with it, whatever the speaker plays (a voice or a
/// share as much as the music) softens the first 20 to 40 ms of mine.
#[test]
fn the_music_changes_nothing_to_the_voices() {
    let music = piece(LEFT_HZ, RIGHT_HZ, 0.3);
    let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
    let voice: Vec<Vec<u8>> = sine_at(700.0, 0.3, 48_000, SAMPLE_RATE)
        .as_chunks::<FRAME_SAMPLES>()
        .0
        .iter()
        .map(|frame| encoder.encode(frame).unwrap().to_vec())
        .collect();
    let played = |with_voice: bool, with_music: bool| {
        let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
        let mut sent = Vec::new();
        for (index, (voice, music)) in voice.iter().zip(&music).enumerate() {
            if with_voice {
                let frame = IncomingFrame {
                    user_id: user(7),
                    rtp_time: (index * FRAME_SAMPLES) as u64,
                    payload: Arc::from(voice.as_slice()),
                };
                rig.incoming.try_send(frame).unwrap();
            }
            if with_music {
                rig.music.try_send(frame(index, music)).unwrap();
            }
            // Half a second of silence, then my voice.
            let quiet = if index < 25 { 0.0 } else { 0.3 };
            let mic = sine_at(500.0, quiet, 480, SAMPLE_RATE);
            rig.tick(&mic);
            rig.tick(&mic);
            sent.push(rig.sent());
        }
        (rig.played, sent)
    };
    let (both, sent_with_it) = played(true, true);
    let (voice, sent_without) = played(true, false);
    let (music, _) = played(false, true);
    assert!(sent_without.iter().flatten().count() > 20);
    assert_eq!(sent_with_it, sent_without);
    assert!(rms(&voice[SETTLED..]) > 0.15);
    // At half, the volume before any is chosen.
    let level = 0.3 * MUSIC_FULL_LEVEL / 2.0;
    let heard = amplitude_at(&music[SETTLED..], LEFT_HZ);
    assert!(near(heard, level, level, 0.03), "{heard}, not {level}");
    for index in 0..both.len() {
        let gap = (both[index] - music[index] - voice[index]).abs();
        assert!(gap < 1e-5, "{gap} at {index}");
    }
}

/// Three shares, the music and a voice at full scale: all are heard, and the
/// mix never goes over it.
#[test]
fn three_shares_the_music_and_a_voice_do_not_saturate() {
    const TONES: [f32; 5] = [LEFT_HZ, RIGHT_HZ, 1_700.0, 2_500.0, 3_300.0];
    let [music, first, second, third, _] = TONES.map(|tone| piece(tone, tone, 0.9));
    let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
    let voice = sine_at(TONES[4], 0.9, 48_000, SAMPLE_RATE);
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
    rig.commands.send(volume(100)).unwrap();
    let heard = HeardShares::new([1, 2, 3].map(|id| (user(id), UserVolume::NORMAL)));
    rig.commands.send(Command::Shares(heard)).unwrap();
    for (index, voice) in voice.as_chunks::<FRAME_SAMPLES>().0.iter().enumerate() {
        let sent = |id, packet: &[u8]| IncomingFrame {
            user_id: user(id),
            rtp_time: (index * FRAME_SAMPLES) as u64,
            payload: Arc::from(packet),
        };
        for (id, packets) in [(1, &first), (2, &second), (3, &third)] {
            rig.share.try_send(sent(id, &packets[index])).unwrap();
        }
        let voice = encoder.encode(voice).unwrap();
        rig.incoming.try_send(sent(4, voice)).unwrap();
        rig.music.try_send(frame(index, &music[index])).unwrap();
        rig.tick(&[0.0; 480]);
        rig.tick(&[0.0; 480]);
    }
    let left = &rig.played;
    let loudest = left.iter().fold(0.0_f32, |most, s| most.max(s.abs()));
    assert!((0.95..=1.0).contains(&loudest), "{loudest}");
    let levels = TONES.map(|tone| amplitude_at(&left[SETTLED..], tone));
    // The limiter lowers them all alike, the music from its own level.
    let alone = [0.9 * MUSIC_FULL_LEVEL, 0.9, 0.9, 0.9, 0.9];
    for (level, alone) in levels.iter().zip(alone) {
        assert!(*level > 0.4 * alone, "{levels:?}");
    }
}
