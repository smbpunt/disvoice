//! Open microphone and speaker, as seen by the processing thread: rate
//! conversion and splitting between the devices' ring buffers
//! and the chains' 48 kHz blocks.

use crate::audio::codec::STEREO_FRAME_SAMPLES;
use crate::audio::device::{CaptureLink, PlaybackLink};
use crate::audio::resample::Resampler;
use crate::audio::{BLOCK_SAMPLES, SAMPLE_RATE};

/// Audio kept ahead for the speaker, in ms, beyond the largest
/// call of its callback: covers the rhythm of the processing thread (`POLL`)
/// and its delays. More lead would delay the voice by as much (mouth-to-ear
/// delay).
const OUTPUT_MARGIN_MS: u32 = 10;

/// Open microphone: samples at the device's rate, converted to
/// 48 kHz then split into 10 ms blocks.
pub(super) struct InputPath {
    link: CaptureLink,
    resampler: Resampler,
    raw: Vec<f32>,
    pending: Vec<f32>,
}

impl InputPath {
    pub(super) fn new(link: CaptureLink) -> Self {
        Self {
            resampler: Resampler::new(link.sample_rate, SAMPLE_RATE),
            link,
            raw: Vec::new(),
            pending: Vec::new(),
        }
    }

    /// Reads everything the microphone callback has written.
    pub(super) fn read(&mut self) {
        while let Ok(sample) = self.link.consumer.pop() {
            self.raw.push(sample);
        }
        self.resampler.process(&self.raw, &mut self.pending);
        self.raw.clear();
    }

    pub(super) fn next_block(&mut self) -> Option<[f32; BLOCK_SAMPLES]> {
        let chunk = self.pending.get(..BLOCK_SAMPLES)?;
        let mut block = [0.0; BLOCK_SAMPLES];
        block.copy_from_slice(chunk);
        self.pending.drain(..BLOCK_SAMPLES);
        Some(block)
    }
}

/// Open speaker: 48 kHz stereo frames converted to its
/// rate, channel by channel.
pub(super) struct OutputPath {
    pub(super) link: PlaybackLink,
    resamplers: [Resampler; 2],
    /// Trame en cours, canal par canal.
    channels: [Vec<f32>; 2],
    converted: [Vec<f32>; 2],
    margin: usize,
}

impl OutputPath {
    pub(super) fn new(link: PlaybackLink) -> Self {
        let resampler = Resampler::new(SAMPLE_RATE, link.sample_rate);
        Self {
            resamplers: [resampler.clone(), resampler],
            margin: (link.sample_rate * OUTPUT_MARGIN_MS / 1000) as usize,
            link,
            channels: [Vec::new(), Vec::new()],
            converted: [Vec::new(), Vec::new()],
        }
    }

    /// The speaker must always find enough to fill its next
    /// call, but no more: each sample of lead is delay.
    pub(super) fn needs_more(&self) -> bool {
        self.link.queued() < self.link.period() + self.margin
    }

    /// Writes an interleaved stereo frame.
    pub(super) fn write(&mut self, frame: &[f32; STEREO_FRAME_SAMPLES]) {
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
