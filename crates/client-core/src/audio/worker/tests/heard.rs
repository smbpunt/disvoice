//! What the chain sent from an opening on, decoded, and how much of the
//! sounds of the scene it carries.

use super::scene::MS;
use super::*;

/// Decoded sound searched for A: more than what the chain and the device
/// can hold back.
const EARLY: usize = 80 * MS;

/// Widest shift searched between two takes, in samples: beyond the delay of
/// "Advanced".
const SHIFT: i64 = 1_600;

/// Frames sent, decoded.
pub(super) struct Heard {
    /// Decoded sound, gaps left silent.
    decoded: Vec<f32>,
    /// Position of the first frame, in samples since the chain started.
    first: usize,
    /// Position of the first sample captured after the opening.
    edge: usize,
    /// What was captured before the opening.
    a: Vec<f32>,
}

impl Heard {
    pub(super) fn new(frames: &[OutgoingFrame], edge: usize, a: Vec<f32>) -> Self {
        let mut decoder = VoiceDecoder::new().unwrap();
        let first = frames.first().map_or(0, |frame| frame.sequence);
        let mut decoded = Vec::new();
        for frame in frames {
            let mut pcm = [0.0; FRAME_SAMPLES];
            decoder.decode(&frame.payload, &mut pcm).unwrap();
            decoded.resize((frame.sequence - first) as usize * FRAME_SAMPLES, 0.0);
            decoded.extend_from_slice(&pcm);
        }
        Self {
            decoded,
            first: first as usize * FRAME_SAMPLES,
            edge,
            a,
        }
    }

    /// How much of A the first frames carry, 1 being A as it was captured.
    /// `inverted` is the same take with A inverted: half their difference
    /// holds A alone, what followed the opening being the same in both. The
    /// largest share is searched by sliding A over it, 10 ms at a time.
    pub(super) fn trace_of_a(&self, inverted: &Self) -> f32 {
        let window = 10 * MS;
        let a = &self.a[self.a.len().saturating_sub(200 * MS)..];
        let start = self.first_frame().min(inverted.first_frame());
        let ours = self.sound_since(start, EARLY);
        let theirs = inverted.sound_since(start, EARLY);
        let pairs = ours.iter().zip(&theirs);
        let left: Vec<f32> = pairs.map(|(one, other)| (one - other) / 2.0).collect();
        let mut largest: f32 = 0.0;
        for heard in left.chunks_exact(window) {
            for from in (0..a.len() - window).step_by(2) {
                let piece = &a[from..from + window];
                largest = largest.max(projection(heard, piece).abs() * rms(piece));
            }
        }
        largest / rms(a)
    }

    /// Decoded sound from `since` samples after the opening on.
    fn sound_since(&self, since: i64, len: usize) -> Vec<f32> {
        let start = self.edge as i64 + since - self.first as i64;
        (start..start + len as i64)
            .map(|index| {
                let index = usize::try_from(index).ok();
                let sample = index.and_then(|index| self.decoded.get(index));
                sample.copied().unwrap_or(0.0)
            })
            .collect()
    }

    /// Loudest 5 ms of the first frames.
    pub(super) fn loudest(&self) -> f32 {
        let early = &self.decoded[..EARLY.min(self.decoded.len())];
        early.chunks(5 * MS).map(rms).fold(0.0, f32::max)
    }

    /// Delay of this take behind `reference`, in samples, and their
    /// likeness at that delay, 1 being the same sound: compared over 100 ms,
    /// from 50 ms after the opening on.
    pub(super) fn delay_behind(&self, reference: &Self) -> (i64, f32) {
        let (start, len) = (50 * MS as i64, 100 * MS);
        let expected = reference.sound_since(start, len);
        let heard = self.sound_since(start - SHIFT, len + 2 * SHIFT as usize);
        let likeness = |shift: i64| {
            let piece = &heard[(shift + SHIFT) as usize..][..len];
            projection(piece, &expected) * rms(&expected) / rms(piece)
        };
        (-SHIFT..=SHIFT)
            .map(|shift| (shift, likeness(shift)))
            .max_by(|one, other| one.1.total_cmp(&other.1))
            .unwrap()
    }

    /// Start of the first frame, in samples after the opening.
    pub(super) fn first_frame(&self) -> i64 {
        self.first as i64 - self.edge as i64
    }
}

/// Share of `sound` in `heard`, 1 being the sound itself.
fn projection(heard: &[f32], sound: &[f32]) -> f32 {
    let dot: f32 = heard.iter().zip(sound).map(|(a, b)| a * b).sum();
    let energy: f32 = sound.iter().map(|sample| sample * sample).sum();
    if energy > 0.0 { dot / energy } else { 0.0 }
}
