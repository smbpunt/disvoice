//! The heaviest scene (F461): sixteen voices and three shares at once. What
//! one step of the audio thread takes, and what the callbacks allocate.

use std::time::Instant;

use super::*;
use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder};
use crate::audio::test_alloc::allocations;
use crate::audio::test_signals::amplitude_at;

const VOICES: u64 = 16;
const SHARERS: [u64; 3] = [101, 102, 103];

/// Tones of the voices and of the shares.
const VOICE_HZ: f32 = 500.0;
const SHARE_HZ: f32 = 1_300.0;

/// Frames played, 20 ms each.
const FRAMES: usize = 150;

fn voice_packets() -> Vec<Arc<[u8]>> {
    let mut encoder = VoiceEncoder::new(Bitrate::DEFAULT).unwrap();
    let signal = sine_at(VOICE_HZ, 0.01, FRAMES * FRAME_SAMPLES, SAMPLE_RATE);
    let frames = signal.as_chunks::<FRAME_SAMPLES>().0.iter();
    frames
        .map(|frame| Arc::from(encoder.encode(frame).unwrap()))
        .collect()
}

fn share_packets() -> Vec<Arc<[u8]>> {
    let mut encoder = ShareAudioEncoder::new().unwrap();
    let signal = sine_at(SHARE_HZ, 0.05, FRAMES * FRAME_SAMPLES, SAMPLE_RATE);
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

/// What the scene cost.
struct Cost {
    /// Time of the steps of the audio thread, for each 20 ms played.
    steps: Vec<Duration>,
    /// Allocations of the two callbacks.
    allocated: usize,
    left: Vec<f32>,
}

fn play(rig: &mut Rig) -> Cost {
    let (voice, share) = (voice_packets(), share_packets());
    let mic = [0.0; 960];
    let mut out = [0.0; 960];
    let mut cost = Cost {
        steps: Vec::with_capacity(FRAMES),
        allocated: 0,
        left: Vec::with_capacity(FRAMES * FRAME_SAMPLES),
    };
    for frame in 0..FRAMES {
        let sent = |id, packets: &[Arc<[u8]>]| IncomingFrame {
            user_id: user(id),
            rtp_time: (frame * FRAME_SAMPLES) as u64,
            payload: Arc::clone(&packets[frame]),
        };
        for id in 1..=VOICES {
            rig.incoming.try_send(sent(id, &voice)).unwrap();
        }
        for id in SHARERS {
            rig.share.try_send(sent(id, &share)).unwrap();
        }
        let mut spent = Duration::ZERO;
        for _ in 0..2 {
            rig.clock.advance(TICK);
            cost.allocated += allocations(|| rig.mic.write(&mic, identity));
            let started = Instant::now();
            assert_eq!(rig.worker.step(), Flow::Continue);
            spent += started.elapsed();
            cost.allocated += allocations(|| rig.speaker.fill(&mut out, identity));
            cost.left.extend(out.iter().step_by(2));
        }
        cost.steps.push(spent);
    }
    cost
}

fn hear_all(rig: &Rig) {
    let heard = SHARERS.map(|id| (user(id), UserVolume::NORMAL));
    let heard = Command::Shares(HeardShares::new(heard));
    rig.commands.send(heard).unwrap();
}

/// Voices and shares all come out; mixing 20 ms of them takes the audio thread
/// less than half of that, even in a debug build (median: a loaded machine can
/// stop any thread for a while).
#[test]
fn sixteen_voices_and_three_shares_fit_in_a_step_of_the_audio_thread() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
    hear_all(&rig);
    let mut cost = play(&mut rig);
    // After the first second, once the jitter buffers are full.
    let steady = &cost.left[SAMPLE_RATE as usize..];
    let levels = [VOICE_HZ, SHARE_HZ].map(|tone| amplitude_at(steady, tone));
    assert!((levels[0] - 0.16).abs() < 0.02, "{levels:?}");
    assert!((levels[1] - 0.15).abs() < 0.02, "{levels:?}");
    cost.steps.sort_unstable();
    let median = cost.steps[FRAMES / 2];
    println!(
        "T173_STEP median={median:?} max={:?}",
        cost.steps[FRAMES - 1]
    );
    assert!(median < Duration::from_millis(10), "{median:?} for 20 ms");
}

/// The callbacks of the devices neither allocate nor free anything, with three
/// shares that start, are cut, and give their lanes back.
#[test]
fn the_audio_callbacks_allocate_nothing() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
    hear_all(&rig);
    assert_eq!(play(&mut rig).allocated, 0);
    let none = Command::Shares(HeardShares::default());
    rig.commands.send(none).unwrap();
    let cut = play(&mut rig);
    assert_eq!(cut.allocated, 0);
    let steady = &cut.left[SAMPLE_RATE as usize..];
    assert!(amplitude_at(steady, SHARE_HZ) < 0.01);
}
