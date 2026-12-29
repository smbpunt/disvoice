//! Tests of the lane of the music: gain, silences, headset, channel left.

use std::ops::Range;
use std::sync::Arc;

use disvoice_protocol::{PriorityAttenuation, UserId};

use super::*;
use crate::audio::SAMPLE_RATE;
use crate::audio::test_signals::{amplitude_at, near, sine_at, stereo_packets};

const FRAME: Duration = Duration::from_millis(20);

/// Frames of each piece: 4 s.
const FRAMES: usize = 200;

/// Two pieces, told apart by their tone.
const TONES: [f32; 2] = [400.0, 1_000.0];

/// Amplitude of the pieces.
const LOUD: f32 = 0.4;

/// Their level once heard, at 100%.
const HEARD: f32 = LOUD * MUSIC_FULL_LEVEL;

/// Lead of the buffer, in frames.
const LEAD: usize = 5;

fn volume(percent: u16) -> ListenVolume {
    ListenVolume::from_percent(percent).unwrap()
}

/// Lowered by this many percent.
fn lowered(percent: u32) -> Duck {
    Duck::Others {
        attenuation: PriorityAttenuation::from_percent(percent).unwrap(),
        except: [UserId::new(1).unwrap()].into(),
    }
}

/// Same tone in both ears, encoded.
fn tone(frequency: f32) -> Vec<Arc<[u8]>> {
    let signal = sine_at(frequency, LOUD, FRAMES * FRAME_SAMPLES, SAMPLE_RATE);
    stereo_packets(&signal, &signal)
}

/// The lane, fed at the pace of the channel.
struct Scene {
    lane: MusicLane,
    pieces: [Vec<Arc<[u8]>>; 2],
    /// Time of the channel, in frames.
    time: usize,
    headset: MuteState,
}

impl Scene {
    /// At 100%.
    fn new() -> Self {
        let mut lane = MusicLane::new();
        lane.set_volume(volume(100));
        Self {
            lane,
            pieces: TONES.map(tone),
            time: 0,
            headset: MuteState::Open,
        }
    }

    fn now(&self) -> Duration {
        FRAME * self.time as u32
    }

    /// The next 20 ms, this frame of this piece having come.
    fn step(&mut self, coming: Option<(usize, usize)>) -> Vec<f32> {
        if let Some((piece, frame)) = coming {
            let frame = MusicFrame {
                rtp_time: (self.time * FRAME_SAMPLES) as u64,
                payload: Arc::clone(&self.pieces[piece][frame]),
            };
            self.lane.push(frame, self.now()).unwrap();
        }
        let mut mix = [0.0; STEREO_FRAME_SAMPLES];
        self.lane.add_to(&mut mix, self.now(), self.headset);
        self.time += 1;
        mix.iter().step_by(2).copied().collect()
    }

    /// These frames of a piece, one every 20 ms.
    fn play(&mut self, piece: usize, frames: Range<usize>) -> Vec<f32> {
        frames
            .flat_map(|frame| self.step(Some((piece, frame))))
            .collect()
    }

    /// Nothing comes.
    fn wait(&mut self, frames: usize) -> Vec<f32> {
        (0..frames).flat_map(|_| self.step(None)).collect()
    }
}

fn assert_level(played: &[f32], frequency: f32, expected: f32) {
    let found = amplitude_at(played, frequency);
    assert!(
        near(found, expected, HEARD, 0.03),
        "{found}, not {expected}"
    );
}

/// No sample further from the one before than what the tone itself does, at
/// this amplitude.
fn assert_no_click(played: &[f32], frequency: f32, amplitude: f32) {
    let steepest = amplitude * std::f32::consts::TAU * frequency / SAMPLE_RATE as f32 * 1.3;
    for (index, pair) in played.windows(2).enumerate() {
        let step = (pair[1] - pair[0]).abs();
        assert!(step < steepest, "step of {step} at {index}");
    }
}

fn silent(played: &[f32]) -> bool {
    played.iter().all(|sample| *sample == 0.0)
}

/// F433, F526: what is heard is my volume times what the priority leaves,
/// once; 100 ms down, 500 ms up.
#[test]
fn a_priority_speaker_lowers_the_music_once() {
    for (mine, percent) in [(100, 70), (40, 70), (50, 50), (100, 0), (80, 100)] {
        let mut scene = Scene::new();
        scene.lane.set_volume(volume(mine));
        let full = HEARD * f32::from(mine) / 100.0;
        let low = full * (100 - percent) as f32 / 100.0;
        scene.play(0, 0..20);
        assert_level(&scene.play(0, 20..45), TONES[0], full);
        scene.lane.set_duck(&lowered(percent));
        scene.play(0, 45..50);
        assert_level(&scene.play(0, 50..75), TONES[0], low);
        scene.lane.set_duck(&Duck::Off);
        scene.play(0, 75..100);
        assert_level(&scene.play(0, 100..125), TONES[0], full);
    }
}

/// F436: halfway through the fades, and no step along them.
#[test]
fn the_fades_are_those_of_the_shares() {
    let mut scene = Scene::new();
    scene.play(0, 0..30);
    scene.lane.set_duck(&lowered(100));
    let down = scene.play(0, 30..40);
    // The fifth of five frames goes from 20% to nothing.
    assert_level(
        &down[4 * FRAME_SAMPLES..5 * FRAME_SAMPLES],
        TONES[0],
        0.1 * HEARD,
    );
    assert!(silent(&down[5 * FRAME_SAMPLES..]));
    scene.lane.set_duck(&Duck::Off);
    let up = scene.play(0, 40..70);
    assert_level(
        &up[12 * FRAME_SAMPLES..13 * FRAME_SAMPLES],
        TONES[0],
        0.5 * HEARD,
    );
    assert_no_click(&[down, up].concat(), TONES[0], HEARD);
}

/// F436: a piece that starts while someone has the priority is lowered from
/// its first sound.
#[test]
fn the_music_that_starts_meanwhile_is_born_lowered() {
    let mut scene = Scene::new();
    scene.lane.set_duck(&lowered(90));
    let played = scene.play(0, 0..40);
    assert!(!silent(&played));
    assert!(played.iter().all(|sample| sample.abs() < 0.12 * HEARD));

    // Nor does it rise from there when the priority ended just before.
    let mut scene = Scene::new();
    scene.lane.set_duck(&lowered(90));
    scene.wait(10);
    scene.lane.set_duck(&Duck::Off);
    let played = scene.play(0, 0..12);
    assert_level(&played[8 * FRAME_SAMPLES..], TONES[0], HEARD);
}

/// F544: a pause, the piece that comes back, a change of volume: no click,
/// and silence between.
#[test]
fn the_music_stops_and_comes_back_without_a_click() {
    for frames in 20..27 {
        let mut scene = Scene::new();
        let mut played = scene.play(0, 0..frames);
        played.extend(scene.wait(LEAD));
        assert!(silent(&scene.wait(100)));
        played.extend(scene.play(0, frames..frames + 20));
        scene.lane.set_volume(volume(0));
        played.extend(scene.play(0, frames + 20..frames + 21));
        assert!(silent(&scene.play(0, frames + 21..frames + 25)));
        scene.lane.set_volume(volume(100));
        played.extend(scene.play(0, frames + 25..frames + 40));
        assert_level(&played[played.len() - 4_800..], TONES[0], HEARD);
        assert_no_click(&played, TONES[0], HEARD);
    }
}

/// Headset muted: nothing is decoded, and the music goes on: what comes back is
/// what plays now, not what was missed.
#[test]
fn a_muted_headset_decodes_nothing_and_the_music_goes_on() {
    let mut scene = Scene::new();
    scene.play(0, 0..20);
    assert!(!scene.lane.is_stale());
    scene.headset = MuteState::Deafened;
    assert!(silent(&scene.play(0, 20..60)));
    assert!(silent(&scene.play(1, 60..100)));
    assert!(scene.lane.is_stale());
    scene.headset = MuteState::Open;
    let back = scene.play(1, 100..130);
    assert_no_click(&back, TONES[1], HEARD);
    assert_level(&back[10 * FRAME_SAMPLES..], TONES[1], HEARD);
    assert_level(&back[2 * FRAME_SAMPLES..], TONES[0], 0.0);
    // The microphone alone changes nothing.
    scene.headset = MuteState::MicMuted;
    assert_level(&scene.play(1, 130..155), TONES[1], HEARD);
}

/// The music ends while the headset is muted: its last frames are not kept for
/// when the sound comes back.
#[test]
fn an_end_missed_with_the_headset_muted_is_not_heard_later() {
    let mut scene = Scene::new();
    scene.play(0, 0..20);
    scene.headset = MuteState::Deafened;
    scene.play(0, 20..60);
    scene.wait(50);
    scene.headset = MuteState::Open;
    assert!(silent(&scene.wait(50)));
}

/// A lost frame is made up by the decoder.
#[test]
fn a_lost_frame_leaves_no_hole() {
    let mut scene = Scene::new();
    scene.play(0, 0..30);
    let mut played = scene.wait(1);
    played.extend(scene.play(0, 31..50));
    for (index, frame) in played.chunks(FRAME_SAMPLES).enumerate() {
        let level = amplitude_at(frame, TONES[0]);
        assert!(level > 0.7 * HEARD, "{level} at {index}");
    }
}

/// Channel left: the music fades out, what waited is not heard, and that of the
/// other channel starts by itself, lowered from the start if it is to be.
#[test]
fn the_music_of_the_channel_left_does_not_follow() {
    let mut scene = Scene::new();
    let mut played = scene.play(0, 0..23);
    scene.lane.forget(scene.headset);
    assert!(!scene.lane.is_open());
    let end = scene.wait(1);
    assert!(!silent(&end));
    played.extend(end);
    assert_no_click(&played, TONES[0], HEARD);
    assert!(silent(&scene.wait(5)));

    let other = scene.play(1, 0..40);
    assert_level(&other[10 * FRAME_SAMPLES..], TONES[0], 0.0);
    assert_level(&other[10 * FRAME_SAMPLES..], TONES[1], HEARD);

    // Headset muted, nothing of it is left for later.
    scene.headset = MuteState::Deafened;
    scene.lane.forget(scene.headset);
    scene.headset = MuteState::Open;
    assert!(silent(&scene.wait(5)));
}

/// Silent for ten seconds, the decoder is freed; the next piece opens another.
#[test]
fn a_long_silence_frees_the_decoder() {
    let mut scene = Scene::new();
    scene.play(0, 0..20);
    scene.wait(499);
    assert!(scene.lane.is_open());
    scene.wait(1);
    assert!(!scene.lane.is_open());
    assert_level(&scene.play(1, 0..40)[9_600..], TONES[1], HEARD);
}

/// A jump goes from one frame to the other without a step at either end.
#[test]
fn a_jump_is_crossfaded_in_10_ms() {
    let mut frame = [0.5; STEREO_FRAME_SAMPLES];
    crossfade(&mut frame, &[-0.5; STEREO_FRAME_SAMPLES]);
    assert_eq!(frame[..2], [0.5, 0.5]);
    assert_eq!(frame[2 * CROSSFADE..], [-0.5; STEREO_FRAME_SAMPLES / 2]);
    let left: Vec<f32> = frame.iter().step_by(2).copied().collect();
    for pair in left.windows(2) {
        assert!((0.0..0.003).contains(&(pair[0] - pair[1])), "{pair:?}");
    }
}

/// A packet that is not Opus is made up, like a lost one.
#[test]
fn an_unreadable_frame_is_concealed() {
    let mut scene = Scene::new();
    scene.play(0, 0..20);
    let time = scene.time;
    scene.pieces[0][20] = Arc::from([0xff, 0xff, 0xff].as_slice());
    let played = scene.play(0, 20..40);
    assert_eq!(scene.time, time + 20);
    assert_level(&played[10 * FRAME_SAMPLES..], TONES[0], HEARD);
    assert!(played.chunks(FRAME_SAMPLES).all(|frame| !silent(frame)));
}
