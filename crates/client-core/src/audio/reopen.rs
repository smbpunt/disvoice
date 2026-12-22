//! What the transmit chain throws away when the microphone opens (F447):
//! everything captured before the opening. Pure type, without a clock or a
//! device: the captured blocks arrive with the number of samples that
//! precede the opening, already deduced from the capture timestamps.
//!
//! Each stage delays the signal: a block that comes out does not hold what
//! has just come in. The content is therefore judged on the instant it was
//! captured, the position of the block minus the delay of the stages:
//!
//! - after echo cancellation ([`Reopening::enter`]), what was captured
//!   before the opening is silenced, so that noise reduction, whose
//!   transform windows would smear it over what follows, never hears it;
//! - after noise reduction ([`Reopening::leave`]), the samples that still
//!   stand for a sound captured before the opening are counted, and the
//!   frame does not take them.
//!
//! Nothing captured after the opening is thrown away: it is only faded in
//! over [`FADE_SAMPLES`], under which the filters of echo cancellation
//! finish ringing with the previous sound.
//!
//! The blocks captured before the opening still go through echo
//! cancellation, which needs an unbroken microphone to stay aligned with
//! the speaker: that is how the input buffers are emptied.

use super::BLOCK_SAMPLES;

/// Fade-in of the first sound after an opening: 10 ms at 48 kHz.
const FADE_SAMPLES: usize = 480;

/// 10 ms block from the microphone, at 48 kHz.
#[derive(Debug, Clone)]
pub(crate) struct CapturedBlock {
    pub(crate) samples: [f32; BLOCK_SAMPLES],
    /// First samples of the block, captured before the last opening of the
    /// microphone.
    pub(crate) stale: usize,
}

/// First sample captured after the last opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    /// Not captured yet: everything that comes in precedes it.
    Awaited,
    /// Its position, in samples since the start of the chain.
    At(usize),
}

/// Follows the last opening through the chain.
#[derive(Debug)]
pub(crate) struct Reopening {
    edge: Edge,
    /// Position of the current block.
    position: usize,
}

impl Default for Reopening {
    /// The chain starts: nothing was captured before.
    fn default() -> Self {
        Self {
            edge: Edge::At(0),
            position: 0,
        }
    }
}

impl Reopening {
    /// The microphone has just opened.
    pub(crate) fn open(&mut self) {
        self.edge = Edge::Awaited;
    }

    /// Block that has just gone through echo cancellation, which delays it by
    /// `delay` samples; its first `stale` captured samples precede the
    /// opening. Silences what was captured before the opening and fades in
    /// what follows.
    pub(crate) fn enter(&mut self, block: &mut [f32; BLOCK_SAMPLES], stale: usize, delay: usize) {
        if self.edge == Edge::Awaited && stale < BLOCK_SAMPLES {
            self.edge = Edge::At(self.position + stale);
        }
        let silent = self.rejected(delay);
        block[..silent].fill(0.0);
        let Edge::At(edge) = self.edge else {
            return;
        };
        for (index, sample) in block.iter_mut().enumerate().skip(silent) {
            let since = (self.position + index).saturating_sub(edge + delay);
            if since >= FADE_SAMPLES {
                return;
            }
            let rise = since as f32 / FADE_SAMPLES as f32;
            // Squared: slow at first, while the filters still ring.
            *sample *= rise * rise;
        }
    }

    /// The same block at the end of the chain, delayed by `delay` samples in
    /// all: number of its first samples that stand for a sound captured
    /// before the opening.
    pub(crate) fn leave(&mut self, delay: usize) -> usize {
        let rejected = self.rejected(delay);
        self.position += BLOCK_SAMPLES;
        rejected
    }

    /// First samples of the current block whose content, `delay` samples
    /// older, precedes the opening.
    fn rejected(&self, delay: usize) -> usize {
        match self.edge {
            Edge::Awaited => BLOCK_SAMPLES,
            Edge::At(edge) => (edge + delay)
                .saturating_sub(self.position)
                .min(BLOCK_SAMPLES),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = BLOCK_SAMPLES;

    /// Passes blocks of ones, delayed by `echo` then `denoise` samples in
    /// all; returns for each block what enters noise reduction and the
    /// samples rejected at the end.
    fn pass(
        reopening: &mut Reopening,
        stale: &[usize],
        echo: usize,
        denoise: usize,
    ) -> Vec<([f32; N], usize)> {
        stale
            .iter()
            .map(|stale| {
                let mut block = [1.0; N];
                reopening.enter(&mut block, *stale, echo);
                (block, reopening.leave(echo + denoise))
            })
            .collect()
    }

    /// Without delay, the cut falls in the middle of the block that holds the
    /// opening, to the sample.
    #[test]
    fn the_edge_falls_on_the_first_sample_captured_after_the_opening() {
        let mut reopening = Reopening::default();
        pass(&mut reopening, &[0, 0], 0, 0);
        reopening.open();
        let blocks = pass(&mut reopening, &[N, N, 100, 0, 0], 0, 0);
        let rejected: Vec<usize> = blocks.iter().map(|(_, rejected)| *rejected).collect();
        assert_eq!(rejected, [N, N, 100, 0, 0]);
        assert!(blocks[1].0.iter().all(|sample| *sample == 0.0));
        let edge = &blocks[2].0;
        assert!(edge[..=100].iter().all(|sample| *sample == 0.0));
        assert!(edge[101..].iter().all(|sample| *sample > 0.0));
        let faded = 100 + FADE_SAMPLES - N;
        assert!(blocks[3].0[..faded].iter().all(|sample| *sample < 1.0));
        assert!(blocks[3].0[faded..].iter().all(|sample| *sample == 1.0));
        assert_eq!(blocks[4].0, [1.0; N], "faded in only once");
    }

    /// The content is judged on the instant it was captured: the delays push
    /// the cut back, that of noise reduction only at the end of the chain.
    #[test]
    fn the_delay_of_the_stages_moves_the_edge() {
        let mut reopening = Reopening::default();
        reopening.open();
        let blocks = pass(&mut reopening, &[100, 0, 0, 0, 0], 430, 1_440);
        let rejected: Vec<usize> = blocks.iter().map(|(_, rejected)| *rejected).collect();
        // 100 + 430 + 1440 = 1970 = 4 × 480 + 50.
        assert_eq!(rejected, [N, N, N, N, 50]);
        assert_eq!(blocks[0].0, [0.0; N]);
        assert!(blocks[1].0[..=50].iter().all(|sample| *sample == 0.0));
        assert!(blocks[1].0[51] > 0.0);
    }

    /// A new opening before the end of the previous one starts again.
    #[test]
    fn a_second_opening_replaces_the_first() {
        let mut reopening = Reopening::default();
        reopening.open();
        pass(&mut reopening, &[0], 0, 480);
        reopening.open();
        let blocks = pass(&mut reopening, &[N, 10, 0], 0, 480);
        let rejected: Vec<usize> = blocks.iter().map(|(_, rejected)| *rejected).collect();
        assert_eq!(rejected, [N, N, 10]);
    }
}
