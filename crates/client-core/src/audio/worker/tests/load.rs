//! The heaviest scene (F461, F526): sixteen voices, three shares and the music
//! at once. What one step of the audio thread takes, and the buffers of the callbacks.

use std::time::Instant;

use super::*;
use crate::audio::MUSIC_FULL_LEVEL;
use crate::audio::test_buffers::Buffer;
use crate::audio::test_signals::{amplitude_at, near, stereo_packets};

const VOICES: u64 = 16;
const SHARERS: [u64; 3] = [101, 102, 103];
/// Those who share once the first three are cut.
const NEXT_SHARERS: [u64; 3] = [104, 105, 106];

/// Tones of the voices, of the shares and of the music.
const VOICE_HZ: f32 = 500.0;
const SHARE_HZ: f32 = 1_300.0;
const MUSIC_HZ: f32 = 2_500.0;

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

fn stereo_tone(frequency: f32) -> Vec<Arc<[u8]>> {
    let signal = sine_at(frequency, 0.05, FRAMES * FRAME_SAMPLES, SAMPLE_RATE);
    stereo_packets(&signal, &signal)
}

/// What came out of the scene.
struct Played {
    /// Time of the steps of the audio thread, for each 20 ms played.
    steps: Vec<Duration>,
    left: Vec<f32>,
}

impl Played {
    /// Level of a tone after the first second, once the jitter buffers are
    /// full.
    fn level(&self, tone: f32) -> f32 {
        amplitude_at(&self.left[SAMPLE_RATE as usize..], tone)
    }
}

/// Buffers of the two callbacks.
fn callback_buffers(rig: &Rig) -> Vec<Buffer> {
    [rig.mic.buffers(), rig.speaker.buffers()].concat()
}

/// Plays [`FRAMES`] of the sixteen voices, of the shares of `sharers` and of the
/// music, after `part` times as many. The buffers of the callbacks are checked after each of their calls.
fn play(rig: &mut Rig, sharers: [u64; 3], part: usize) -> Played {
    let (voice, share) = (voice_packets(), stereo_tone(SHARE_HZ));
    let music = stereo_tone(MUSIC_HZ);
    let buffers = callback_buffers(rig);
    let mic = [0.0; 960];
    let mut out = [0.0; 960];
    let mut played = Played {
        steps: Vec::with_capacity(FRAMES),
        left: Vec::with_capacity(FRAMES * FRAME_SAMPLES),
    };
    for frame in 0..FRAMES {
        let sent = |id, packets: &[Arc<[u8]>]| IncomingFrame {
            user_id: user(id),
            rtp_time: ((part * FRAMES + frame) * FRAME_SAMPLES) as u64,
            payload: Arc::clone(&packets[frame]),
        };
        for id in 1..=VOICES {
            rig.incoming.try_send(sent(id, &voice)).unwrap();
        }
        for id in sharers {
            rig.share.try_send(sent(id, &share)).unwrap();
        }
        let music = MusicFrame {
            rtp_time: ((part * FRAMES + frame) * FRAME_SAMPLES) as u64,
            payload: Arc::clone(&music[frame]),
        };
        rig.music.try_send(music).unwrap();
        let mut spent = Duration::ZERO;
        for _ in 0..2 {
            rig.clock.advance(TICK);
            rig.mic.write(&mic, identity);
            assert_eq!(callback_buffers(rig), buffers, "microphone callback");
            let started = Instant::now();
            assert_eq!(rig.worker.step(), Flow::Continue);
            spent += started.elapsed();
            rig.speaker.fill(&mut out, identity);
            assert_eq!(callback_buffers(rig), buffers, "speaker callback");
            played.left.extend(out.iter().step_by(2));
        }
        played.steps.push(spent);
    }
    played
}

fn hear(rig: &Rig, sharers: &[u64]) {
    let heard = sharers.iter().map(|&id| (user(id), UserVolume::NORMAL));
    let heard = Command::Shares(HeardShares::new(heard));
    rig.commands.send(heard).unwrap();
}

/// Voices, shares and music all come out; mixing 20 ms of them takes the audio thread
/// less than half of that, even in a debug build (median: a loaded machine can
/// stop any thread for a while).
#[test]
fn sixteen_voices_and_three_shares_fit_in_a_step_of_the_audio_thread() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
    hear(&rig, &SHARERS);
    let mut played = play(&mut rig, SHARERS, 0);
    let levels = [VOICE_HZ, SHARE_HZ, MUSIC_HZ].map(|tone| played.level(tone));
    assert!((levels[0] - 0.16).abs() < 0.02, "{levels:?}");
    assert!((levels[1] - 0.15).abs() < 0.02, "{levels:?}");
    // At half, the volume before any is chosen.
    let music = 0.05 * MUSIC_FULL_LEVEL / 2.0;
    assert!(near(levels[2], music, music, 0.1), "{levels:?}");
    played.steps.sort_unstable();
    let median = played.steps[FRAMES / 2];
    println!(
        "T173_STEP median={median:?} max={:?}",
        played.steps[FRAMES - 1]
    );
    assert!(median < Duration::from_millis(10), "{median:?} for 20 ms");
}

/// The buffers the callbacks of the devices touch (samples and stamps of the
/// microphone, frames of the speaker) stay where they are, at the same
/// capacity, while the music plays and three shares start, are cut, and give their lanes back to
/// three others: no callback grows or replaces one.
///
/// It does not prove that a callback allocates nothing: memory allocated and
/// freed within the same call goes unseen, as does what the audio library or
/// the system does around the call. That is checked by reading the code.
#[test]
fn the_buffers_of_the_audio_callbacks_never_move_nor_grow() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
    let buffers = callback_buffers(&rig);
    let parts: [(&[u64], [u64; 3], f32); 3] = [
        (&SHARERS, SHARERS, 0.15),
        // Cut, while their sound still arrives.
        (&[], SHARERS, 0.0),
        // Heard only if the three lanes were given back.
        (&NEXT_SHARERS, NEXT_SHARERS, 0.15),
    ];
    for (part, (heard, sending, expected)) in parts.into_iter().enumerate() {
        hear(&rig, heard);
        let level = play(&mut rig, sending, part).level(SHARE_HZ);
        assert!((level - expected).abs() < 0.02, "part {part}: {level}");
    }
    assert_eq!(callback_buffers(&rig), buffers);
}
