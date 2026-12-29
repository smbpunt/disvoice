//! What a client receives of the music, and what it is worth: pure logic. The
//! RTP time says when each frame was due, silences included: a frame missing
//! at reception is told from one that was never sent.

use std::time::Duration;

use super::sound::{self, Mark};

/// Samples of a frame.
const SAMPLES: u64 = 960;

/// Length of a frame, in microseconds.
const FRAME_US: u64 = 20_000;

/// Frame received.
#[derive(Debug, Clone, Copy)]
struct Received {
    at_us: u64,
    /// Beat of the server, counted from the start of the music.
    beat: u64,
    mark: Mark,
}

/// Music received by a client during the measurement.
#[derive(Debug, Default)]
pub(in crate::loadtest) struct HeardMusic {
    frames: Vec<Received>,
    /// Frames that are not those of the program.
    foreign: u64,
    /// Frames received twice, or after a later one.
    disordered: u64,
}

/// What the music of one or several clients is worth.
#[derive(Debug, Default, Clone)]
pub(super) struct Worth {
    pub(super) received: u64,
    /// Sent, and never received.
    pub(super) lost: u64,
    pub(super) foreign: u64,
    pub(super) disordered: u64,
    /// Pieces that began, and jumps in a piece.
    pub(super) cuts: u64,
    /// Longest silence at a cut: what the server left empty.
    pub(super) silence: Duration,
    /// Beats left empty in the middle of a piece: the sound did not come.
    pub(super) empty: u64,
    /// How far each frame was from the beat, in microseconds.
    pub(super) deviations_us: Vec<u64>,
}

impl Worth {
    pub(super) fn add(&mut self, other: Self) {
        self.received += other.received;
        self.lost += other.lost;
        self.foreign += other.foreign;
        self.disordered += other.disordered;
        self.cuts += other.cuts;
        self.silence = self.silence.max(other.silence);
        self.empty += other.empty;
        self.deviations_us.extend(other.deviations_us);
    }
}

impl HeardMusic {
    /// Has anything been heard?
    pub(in crate::loadtest) fn is_heard(&self) -> bool {
        !self.frames.is_empty()
    }

    /// The measurement starts: what came before does not count.
    pub(in crate::loadtest) fn restart(&mut self) {
        *self = Self::default();
    }

    /// Takes a frame of the track of the music.
    pub(in crate::loadtest) fn record(&mut self, payload: &[u8], rtp_time: u64, at_us: u64) {
        let Some(mark) = sound::decode(payload) else {
            self.foreign += 1;
            return;
        };
        let beat = rtp_time / SAMPLES;
        if self.frames.last().is_some_and(|last| last.beat >= beat) {
            self.disordered += 1;
            return;
        }
        self.frames.push(Received { at_us, beat, mark });
    }

    /// What it is worth.
    pub(super) fn worth(&self) -> Worth {
        let mut worth = Worth {
            received: self.frames.len() as u64,
            foreign: self.foreign,
            disordered: self.disordered,
            deviations_us: self.deviations(),
            ..Worth::default()
        };
        for pair in self.frames.windows(2) {
            let (before, after) = (pair[0], pair[1]);
            let beats = after.beat - before.beat;
            let same = before.mark.piece == after.mark.piece;
            let ranks = u64::from(after.mark.rank.wrapping_sub(before.mark.rank));
            if same && ranks == beats {
                worth.lost += beats - 1;
            } else if same && ranks == 1 {
                worth.empty += beats - 1;
            } else {
                worth.cuts += 1;
                let silence = Duration::from_micros((beats - 1) * FRAME_US);
                worth.silence = worth.silence.max(silence);
            }
        }
        worth
    }

    /// Distance of each frame to the regular beat that fits them best: the one
    /// of the median of their delays.
    fn deviations(&self) -> Vec<u64> {
        let late = |frame: &Received| frame.at_us as i64 - (frame.beat * FRAME_US) as i64;
        let mut delays: Vec<i64> = self.frames.iter().map(late).collect();
        let middle = delays.len() / 2;
        if delays.is_empty() {
            return Vec::new();
        }
        let median = *delays.select_nth_unstable(middle).1;
        let distances = delays.into_iter().map(|delay| delay.abs_diff(median));
        distances.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loadtest::music::sound::tests::bytes;

    /// Frames of (beat, piece, rank), each this many µs late.
    fn heard(frames: &[(u64, u32, u32, u64)]) -> Worth {
        let mut heard = HeardMusic::default();
        for (beat, piece, rank, late) in frames {
            let mark = Mark {
                piece: *piece,
                rank: *rank,
            };
            let at = 1_000_000 + beat * FRAME_US + late;
            heard.record(&bytes(mark), beat * SAMPLES, at);
        }
        heard.worth()
    }

    /// A frame that did not arrive is lost; beats that the server left empty
    /// are a silence at a cut, or a sound that did not come.
    #[test]
    fn a_loss_is_told_from_a_silence() {
        let lost = heard(&[(10, 1, 0, 0), (11, 1, 1, 0), (14, 1, 4, 0)]);
        assert_eq!((lost.received, lost.lost, lost.cuts), (3, 2, 0));
        let next = heard(&[(10, 1, 99, 0), (11, 2, 0, 0), (14, 2, 400, 0)]);
        assert_eq!((next.lost, next.cuts), (0, 2));
        assert_eq!(next.silence, Duration::from_millis(40));
        let dry = heard(&[(10, 1, 5, 0), (40, 1, 6, 0)]);
        assert_eq!((dry.lost, dry.empty, dry.cuts), (0, 29, 0));
        let twice = heard(&[(10, 1, 5, 0), (10, 1, 5, 0), (9, 1, 4, 0)]);
        assert_eq!((twice.received, twice.disordered), (1, 2));
    }

    /// The beat is that of the RTP time, wherever the frames are.
    #[test]
    fn the_deviation_is_from_the_beat() {
        let mut frames: Vec<_> = (0..9).map(|beat| (beat, 1, beat as u32, 300)).collect();
        frames.push((500, 2, 0, 4_300));
        let mut worth = heard(&frames);
        worth.deviations_us.sort_unstable();
        assert_eq!(worth.deviations_us[8..], [0, 4_000]);
    }
}
