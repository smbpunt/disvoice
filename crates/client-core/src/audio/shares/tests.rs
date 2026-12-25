//! Tests of the three lanes: mix, cut, lane given back, priority.

use std::sync::Arc;

use disvoice_protocol::PriorityAttenuation;

use super::*;
use crate::audio::SAMPLE_RATE;
use crate::audio::codec::ShareAudioEncoder;
use crate::audio::test_signals::{amplitude_at, sine_at};

const FRAME: Duration = Duration::from_millis(20);

/// Frames of each share: 4 s.
const FRAMES: usize = 200;

/// Tones of the shares, far enough apart to tell them from each other.
const TONES: [f32; 4] = [400.0, 1_000.0, 2_200.0, 3_600.0];

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

fn volume(percent: u16) -> UserVolume {
    UserVolume::from_percent(percent).unwrap()
}

/// Shares heard, with their volume in percent.
fn heard(shares: &[(u64, u16)]) -> HeardShares {
    let shares = shares.iter();
    HeardShares::new(shares.map(|(id, percent)| (user(*id), volume(*percent))))
}

/// Same tone in both ears, encoded.
fn tone(frequency: f32) -> Vec<Arc<[u8]>> {
    let mut encoder = ShareAudioEncoder::new().unwrap();
    let signal = sine_at(frequency, 0.2, FRAMES * FRAME_SAMPLES, SAMPLE_RATE);
    let frames = signal.as_chunks::<FRAME_SAMPLES>().0.iter();
    frames
        .map(|frame| {
            let mut stereo = [0.0; STEREO_FRAME_SAMPLES];
            for (pair, sample) in stereo.as_chunks_mut::<2>().0.iter_mut().zip(frame) {
                pair.fill(*sample);
            }
            Arc::from(encoder.encode(&stereo).unwrap())
        })
        .collect()
}

/// Lanes fed by four sharers (1 to 4) who never stop, whoever is heard.
struct Scene {
    lanes: ShareLanes,
    packets: Vec<Vec<Arc<[u8]>>>,
    frame: usize,
    plays: bool,
}

impl Scene {
    fn new() -> Self {
        Self {
            lanes: ShareLanes::new(),
            packets: TONES.map(tone).to_vec(),
            frame: 0,
            plays: true,
        }
    }

    fn now(&self) -> Duration {
        FRAME * self.frame as u32
    }

    fn follow(&mut self, shares: &[(u64, u16)]) {
        let now = self.now();
        self.lanes.follow(&heard(shares), now, self.plays);
    }

    /// Left ear of the next `frames` frames.
    fn play(&mut self, frames: usize) -> Vec<f32> {
        let mut played = Vec::new();
        for _ in 0..frames {
            let now = self.now();
            for (index, packets) in self.packets.iter().enumerate() {
                let frame = IncomingFrame {
                    user_id: user(index as u64 + 1),
                    rtp_time: (self.frame * FRAME_SAMPLES) as u64,
                    payload: Arc::clone(&packets[self.frame]),
                };
                self.lanes.push(frame, now).unwrap();
            }
            let mut mix = [0.0; STEREO_FRAME_SAMPLES];
            self.lanes.add_to(&mut mix, now, self.plays);
            played.extend(mix.iter().step_by(2));
            self.frame += 1;
        }
        played
    }
}

/// Amplitude of each share in what is played.
fn levels(played: &[f32]) -> [f32; 4] {
    TONES.map(|frequency| amplitude_at(played, frequency))
}

fn assert_levels(played: &[f32], expected: [f32; 4]) {
    let found = levels(played);
    for (level, expected) in found.iter().zip(expected) {
        assert!((level - expected).abs() < 0.015, "{found:?}: {expected}");
    }
}

/// F463: three shares at once, each at its own volume, then cut one by one;
/// when the one that was heard stops, no other starts.
#[test]
fn shares_are_mixed_at_their_own_volume_then_cut_one_by_one() {
    let mut scene = Scene::new();
    scene.follow(&[(1, 100), (2, 50), (3, 150)]);
    scene.play(10);
    assert_levels(&scene.play(25), [0.2, 0.1, 0.3, 0.0]);
    scene.follow(&[(1, 100), (2, 100), (3, 0)]);
    scene.play(1);
    assert_levels(&scene.play(25), [0.2, 0.2, 0.0, 0.0]);
    scene.follow(&[(2, 100), (3, 100)]);
    scene.play(1);
    assert_levels(&scene.play(25), [0.0, 0.2, 0.2, 0.0]);
    scene.follow(&[(3, 100)]);
    scene.play(1);
    assert_levels(&scene.play(25), [0.0, 0.0, 0.2, 0.0]);
    scene.follow(&[]);
    scene.play(1);
    assert!(scene.play(25).iter().all(|sample| *sample == 0.0));
}

/// The lane of a share is given back as soon as it leaves the list, decoder
/// included, and a fourth share takes it at once; frames of a share that is
/// not heard open none.
#[test]
fn a_fourth_share_takes_the_lane_of_the_one_that_stopped() {
    let mut scene = Scene::new();
    let users = |scene: &Scene| scene.lanes.held();
    scene.play(2);
    assert_eq!(users(&scene), []);
    scene.follow(&[(1, 100), (2, 100), (3, 100)]);
    assert_eq!(users(&scene), [1, 2, 3].map(|id| (user(id), false)));
    scene.play(10);
    assert_eq!(users(&scene), [1, 2, 3].map(|id| (user(id), true)));
    // In the same list, the second goes away and the fourth arrives.
    scene.follow(&[(1, 100), (3, 100), (4, 100)]);
    let (held, open) = ([1, 4, 3].map(user), [true, false, true]);
    assert_eq!(
        users(&scene),
        held.into_iter().zip(open).collect::<Vec<_>>()
    );
    scene.play(5);
    assert_levels(&scene.play(25), [0.2, 0.0, 0.2, 0.2]);
    // Never more than three.
    scene.follow(&[(1, 100), (2, 100), (3, 100), (4, 100)]);
    assert_eq!(users(&scene).len(), 3);
    scene.follow(&[]);
    assert_eq!(users(&scene), []);
}

/// No sample further from the one before than what the tone itself does.
fn assert_no_click(played: &[f32], steepest: f32) {
    for (index, pair) in played.windows(2).enumerate() {
        let step = (pair[1] - pair[0]).abs();
        assert!(step < steepest, "step of {step} at {index}");
    }
}

/// A start, a change of volume and a cut make no click, wherever they fall in
/// the sound.
#[test]
fn a_share_starts_changes_and_stops_without_a_click() {
    // Steepest slope of the tone at its loudest here, 200 %.
    let steepest = 0.4 * std::f32::consts::TAU * TONES[0] / SAMPLE_RATE as f32 * 1.3;
    for frames in 5..12 {
        let mut scene = Scene::new();
        let mut played = scene.play(1);
        for percent in [100, 0, 200, 30] {
            scene.follow(&[(1, percent)]);
            played.extend(scene.play(frames));
        }
        scene.follow(&[]);
        played.extend(scene.play(3));
        assert_no_click(&played, steepest);
        assert!(levels(&played)[0] > 0.05, "something was heard");
        assert!(played[played.len() - 1_000..].iter().all(|s| *s == 0.0));
    }
}

/// "Headset muted" cuts them all, the end of a share just cut included; they
/// come back with the headset, those cut meanwhile do not.
#[test]
fn a_muted_headset_cuts_every_share() {
    let mut scene = Scene::new();
    scene.follow(&[(1, 100), (2, 100), (3, 100)]);
    scene.play(10);
    scene.plays = false;
    assert!(scene.play(10).iter().all(|sample| *sample == 0.0));
    scene.follow(&[(1, 100), (3, 100)]);
    assert!(scene.play(10).iter().all(|sample| *sample == 0.0));
    scene.plays = true;
    scene.play(2);
    assert_levels(&scene.play(25), [0.2, 0.0, 0.2, 0.0]);
}

/// F433, F435: a priority speaker lowers every share, on top of its volume,
/// and the one that arrives meanwhile is born lowered.
#[test]
fn a_priority_speaker_lowers_every_share() {
    let mut scene = Scene::new();
    scene.follow(&[(1, 100), (2, 50)]);
    scene.play(10);
    let duck = Duck::Others {
        attenuation: PriorityAttenuation::from_percent(50).unwrap(),
        except: [user(1)].into(),
    };
    scene.lanes.set_duck(&duck);
    // 0.1 s down.
    scene.play(5);
    assert_levels(&scene.play(25), [0.1, 0.05, 0.0, 0.0]);
    scene.follow(&[(1, 100), (2, 50), (3, 100)]);
    scene.play(4);
    assert_levels(&scene.play(25), [0.1, 0.05, 0.1, 0.0]);
    scene.lanes.set_duck(&Duck::Off);
    // 0.5 s up.
    scene.play(25);
    assert_levels(&scene.play(25), [0.2, 0.1, 0.2, 0.0]);
}

/// Channel left: what was received is forgotten, the shares still in the list
/// start afresh; silent for ten seconds, a share frees its decoder.
#[test]
fn a_silent_or_forgotten_share_frees_its_decoder() {
    let mut scene = Scene::new();
    scene.follow(&[(1, 100)]);
    scene.play(10);
    scene.lanes.forget();
    assert_eq!(scene.lanes.held(), [(user(1), false)]);
    scene.play(10);
    assert_eq!(scene.lanes.held(), [(user(1), true)]);
    let later = scene.now() + IDLE_SPEAKER;
    let mut mix = [0.0; STEREO_FRAME_SAMPLES];
    scene.lanes.add_to(&mut mix, later, true);
    assert_eq!(scene.lanes.held(), [(user(1), false)]);
}
