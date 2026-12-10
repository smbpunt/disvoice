//! Adaptive jitter buffer of a speaker. Pure type: arrival and
//! playout instants are given by the caller (injected clock).
//!
//! Frames are filed by number (RTP timestamp / 960). Playout
//! starts when the buffer covers the target, or when the oldest frame
//! has waited the target; the target follows the measured jitter (spread of transit times
//! over the last [`SLOTS`] frames) between 20 and 60 ms. A missing frame is returned as lost
//! (concealment by the decoder); an empty buffer goes back to filling, which
//! lengthens the delay; a lasting excess (clock drift, jitter dropped back)
//! makes a frame be skipped. Memory bounded to [`SLOTS`] frames.

use std::sync::Arc;
use std::time::Duration;

/// Duration of a frame.
pub(crate) const FRAME_DURATION: Duration = Duration::from_millis(20);

/// Frames kept at most (320 ms); beyond that, the stream is judged discontinuous.
pub(crate) const SLOTS: usize = 16;

/// Minimum and maximum target, in frames (20 and 60 ms).
const MIN_TARGET: u64 = 1;
const MAX_TARGET: u64 = 3;

/// Lateness, in frames, beyond which a frame signals a new stream
/// rather than a straggler (1.28 s).
const RESTART_GAP: u64 = 4 * SLOTS as u64;

/// Consecutive excess reads before skipping a frame (200 ms).
const DRIFT_PATIENCE: u32 = 10;

const FRAME_MS: f64 = 20.0;

/// What the player must play during the next 20 ms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Playout {
    /// A received frame, to decode.
    Frame(Arc<[u8]>),
    /// A missing frame, to conceal.
    Lost,
    /// Nothing: the speaker is silent or the buffer is filling.
    Idle,
}

#[derive(Debug, Clone)]
struct Slot {
    index: u64,
    payload: Arc<[u8]>,
    arrival: Duration,
}

/// Jitter buffer of a speaker.
#[derive(Debug)]
pub(crate) struct JitterBuffer {
    slots: [Option<Slot>; SLOTS],
    /// Next frame to play; `None` during filling.
    next: Option<u64>,
    /// Last frame returned (played, concealed or skipped).
    played: Option<u64>,
    /// Transit time of the last received frames, in ms (up to a
    /// constant: sender and receiver clocks).
    transits: [f64; SLOTS],
    measured: usize,
    excess: u32,
}

impl JitterBuffer {
    pub(crate) fn new() -> Self {
        Self {
            slots: [const { None }; SLOTS],
            next: None,
            played: None,
            transits: [0.0; SLOTS],
            measured: 0,
            excess: 0,
        }
    }

    /// Files a frame received at `arrival`. Late frames (already played
    /// or concealed) and duplicates are ignored.
    pub(crate) fn push(&mut self, index: u64, payload: Arc<[u8]>, arrival: Duration) {
        if self.is_discontinuous(index) {
            self.reset();
        }
        self.measure(index, arrival);
        if self.played.is_some_and(|played| index <= played) {
            return;
        }
        let slot = &mut self.slots[slot_of(index)];
        if slot.as_ref().is_some_and(|kept| kept.index >= index) {
            return;
        }
        *slot = Some(Slot {
            index,
            payload,
            arrival,
        });
    }

    /// Frame to play at instant `now`, called every 20 ms.
    pub(crate) fn pop(&mut self, now: Duration) -> Playout {
        let Some(index) = self.next.or_else(|| self.start(now)) else {
            return Playout::Idle;
        };
        match self.take(index) {
            Some(payload) => {
                self.played = Some(index);
                self.next = Some(index + 1);
                self.correct_drift();
                Playout::Frame(payload)
            }
            None if self.newest().is_some() => {
                self.played = Some(index);
                self.next = Some(index + 1);
                Playout::Lost
            }
            None => {
                // Empty buffer: we fill 20 ms by concealment and fill up
                // again; the expected frame stays playable if it arrives.
                self.next = None;
                Playout::Lost
            }
        }
    }

    /// Target delay, between 20 and 60 ms depending on the measured jitter.
    pub(crate) fn target_delay(&self) -> Duration {
        FRAME_DURATION * self.target_frames() as u32
    }

    /// One frame plus the jitter, rounded to the frame: enough to absorb
    /// the gap between the fastest and the slowest frame.
    fn target_frames(&self) -> u64 {
        let frames = ((FRAME_MS + self.jitter_ms()) / FRAME_MS).round();
        (frames as u64).clamp(MIN_TARGET, MAX_TARGET)
    }

    /// Measured jitter: spread of recent transit times, in ms.
    fn jitter_ms(&self) -> f64 {
        let recent = &self.transits[..self.measured.min(SLOTS)];
        let (min, max) = recent.iter().fold(
            (f64::INFINITY, f64::NEG_INFINITY),
            |(min, max), &transit| (min.min(transit), max.max(transit)),
        );
        if recent.is_empty() { 0.0 } else { max - min }
    }

    /// A jump forward of more than [`SLOTS`] frames (long pause), or
    /// backward of more than [`RESTART_GAP`] (new stream), starts again from zero;
    /// a smaller lateness is a straggler frame, ignored.
    fn is_discontinuous(&self, index: u64) -> bool {
        let expected = self
            .next
            .or(self.played.map(|played| played + 1))
            .or_else(|| self.oldest().map(|slot| slot.index));
        expected.is_some_and(|expected| {
            index >= expected + SLOTS as u64 || index + RESTART_GAP <= expected
        })
    }

    fn reset(&mut self) {
        self.slots = [const { None }; SLOTS];
        self.next = None;
        self.played = None;
        self.measured = 0;
        self.excess = 0;
    }

    /// Records the transit time of a frame.
    fn measure(&mut self, index: u64, arrival: Duration) {
        let transit = arrival.as_secs_f64() * 1000.0 - index as f64 * FRAME_MS;
        self.transits[self.measured % SLOTS] = transit;
        self.measured += 1;
    }

    /// Starts playout if the buffer covers the target or if the oldest
    /// frame has waited enough.
    fn start(&mut self, now: Duration) -> Option<u64> {
        let oldest = self.oldest()?;
        let (first, arrival) = (oldest.index, oldest.arrival);
        let newest = self.newest()?;
        let covered = newest - first + 1 >= self.target_frames();
        let waited = now.saturating_sub(arrival) >= self.target_delay();
        if !(covered || waited) {
            return None;
        }
        self.next = Some(first);
        self.next
    }

    /// Too many frames ahead for too long: one is skipped.
    fn correct_drift(&mut self) {
        let (Some(next), Some(newest)) = (self.next, self.newest()) else {
            self.excess = 0;
            return;
        };
        // Frames ahead beyond the target (the played frame counts for one).
        if newest + 1 - next < self.target_frames() {
            self.excess = 0;
            return;
        }
        self.excess += 1;
        if self.excess >= DRIFT_PATIENCE {
            self.excess = 0;
            self.take(next);
            self.played = Some(next);
            self.next = Some(next + 1);
        }
    }

    fn take(&mut self, index: u64) -> Option<Arc<[u8]>> {
        let slot = &mut self.slots[slot_of(index)];
        if slot.as_ref().is_some_and(|kept| kept.index == index) {
            return slot.take().map(|kept| kept.payload);
        }
        None
    }

    fn oldest(&self) -> Option<&Slot> {
        self.slots.iter().flatten().min_by_key(|slot| slot.index)
    }

    fn newest(&self) -> Option<u64> {
        self.slots.iter().flatten().map(|slot| slot.index).max()
    }

    /// Frames ahead of playout.
    #[cfg(test)]
    fn buffered(&self) -> usize {
        self.slots.iter().flatten().count()
    }
}

fn slot_of(index: u64) -> usize {
    (index % SLOTS as u64) as usize
}

#[cfg(test)]
mod tests;
