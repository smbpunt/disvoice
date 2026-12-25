//! Open microphone and speaker, as seen by the processing thread: rate
//! conversion and splitting between the devices' ring buffers
//! and the chains' 48 kHz blocks.

use std::time::Duration;

use crate::audio::codec::STEREO_FRAME_SAMPLES;
use crate::audio::device::PlaybackLink;
use crate::audio::input_ring::CaptureLink;
use crate::audio::reopen::CapturedBlock;
use crate::audio::resample::Resampler;
use crate::audio::{BLOCK_SAMPLES, FRAME_SAMPLES, SAMPLE_RATE};

/// Audio kept ahead for the speaker, in ms, beyond the largest recent
/// call of its callback: covers the rhythm of the processing thread (`POLL`)
/// and its delays. More lead would delay the voice by as much (mouth-to-ear
/// delay).
const OUTPUT_MARGIN_MS: u32 = 10;

/// Open microphone: samples at the device's rate, converted to
/// 48 kHz then split into 10 ms blocks, each saying how much of it was
/// captured before the last opening of the microphone (F447).
pub(super) struct InputPath {
    link: CaptureLink,
    resampler: Resampler,
    raw: Vec<f32>,
    pending: Vec<f32>,
    /// First samples of `pending`, captured before the last opening.
    stale: usize,
    /// Last opening, until a sample captured after it is read.
    opened_at: Option<Duration>,
}

impl InputPath {
    pub(super) fn new(link: CaptureLink) -> Self {
        Self {
            resampler: Resampler::new(link.sample_rate, SAMPLE_RATE),
            link,
            raw: Vec::new(),
            pending: Vec::new(),
            stale: 0,
            opened_at: None,
        }
    }

    /// The microphone opens at `now`: everything already read precedes it,
    /// and what the callback writes next is judged on its capture instant.
    pub(super) fn opened(&mut self, now: Duration) {
        self.stale = self.pending.len();
        self.opened_at = Some(now);
    }

    /// Reads everything the microphone callback has written.
    pub(super) fn read(&mut self) {
        while let Some(stamp) = self.link.read_call(&mut self.raw) {
            if let Some(opened_at) = self.opened_at {
                let before = stamp.captured_before(opened_at, self.link.sample_rate);
                self.convert_stale(before);
            }
            self.resampler.process(&self.raw, &mut self.pending);
            self.raw.clear();
        }
    }

    /// Converts the `before` first samples read, captured before the opening.
    /// At another rate, the first one captured after it goes with them: the
    /// conversion mixes it with its predecessor.
    fn convert_stale(&mut self, before: usize) {
        let mixed = usize::from(self.link.sample_rate != SAMPLE_RATE);
        let stale = (before + mixed).min(self.raw.len());
        if before < self.raw.len() {
            self.opened_at = None;
        }
        self.resampler
            .process(&self.raw[..stale], &mut self.pending);
        self.raw.drain(..stale);
        self.stale = self.pending.len();
    }

    pub(super) fn next_block(&mut self) -> Option<CapturedBlock> {
        let chunk = self.pending.get(..BLOCK_SAMPLES)?;
        let mut samples = [0.0; BLOCK_SAMPLES];
        samples.copy_from_slice(chunk);
        self.pending.drain(..BLOCK_SAMPLES);
        let stale = self.stale.min(BLOCK_SAMPLES);
        self.stale -= stale;
        Some(CapturedBlock { samples, stale })
    }
}

/// Open speaker: 48 kHz stereo frames converted to its
/// rate, channel by channel.
pub(super) struct OutputPath {
    pub(super) link: PlaybackLink,
    resamplers: [Resampler; 2],
    /// Current frame, channel by channel.
    channels: [Vec<f32>; 2],
    converted: [Vec<f32>; 2],
    margin: usize,
    /// Most samples waiting that still leave room for a whole frame.
    room: usize,
}

impl OutputPath {
    pub(super) fn new(link: PlaybackLink) -> Self {
        let resampler = Resampler::new(SAMPLE_RATE, link.sample_rate);
        let frame = FRAME_SAMPLES * link.sample_rate as usize / SAMPLE_RATE as usize;
        Self {
            resamplers: [resampler.clone(), resampler],
            margin: (link.sample_rate * OUTPUT_MARGIN_MS / 1000) as usize,
            // One more: the conversion rounds a frame up or down.
            room: link.producer.buffer().capacity().saturating_sub(frame + 1),
            link,
            channels: [Vec::new(), Vec::new()],
            converted: [Vec::new(), Vec::new()],
        }
    }

    /// The speaker must always find enough to fill its next
    /// call, but no more: each sample of lead is delay. Never more than the
    /// buffer holds: after a call longer than it (late callback), the
    /// processing thread would fill it forever and the voice would stop both
    /// ways.
    pub(super) fn needs_more(&self) -> bool {
        self.link.queued() < (self.link.period() + self.margin).min(self.room)
    }

    /// Writes an interleaved stereo frame. Also logs, once, what the speaker
    /// first asked for: the callback itself must not.
    pub(super) fn write(&mut self, frame: &[f32; STEREO_FRAME_SAMPLES]) {
        if let Some([first, second]) = self.link.take_first_calls() {
            let rate = self.link.sample_rate;
            tracing::info!("speaker at {rate} Hz: first calls of {first} then {second} frames");
        }
        let [left, right] = &mut self.channels;
        for pair in frame.as_chunks::<2>().0 {
            left.push(pair[0]);
            right.push(pair[1]);
        }
        for ((resampler, input), output) in self
            .resamplers
            .iter_mut()
            .zip(&mut self.channels)
            .zip(&mut self.converted)
        {
            resampler.process(input, output);
            input.clear();
        }
        let [left, right] = &mut self.converted;
        for (left, right) in left.drain(..).zip(right.drain(..)) {
            if self.link.producer.push([left, right]).is_err() {
                break;
            }
        }
        left.clear();
        right.clear();
    }
}
