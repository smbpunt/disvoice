//! Micro et haut-parleur ouverts, vus du thread de traitement : conversion
//! de fréquence et découpage entre les tampons circulaires des
//! périphériques et les blocs de 48 kHz des chaînes.

use crate::audio::codec::STEREO_FRAME_SAMPLES;
use crate::audio::device::{CaptureLink, PlaybackLink};
use crate::audio::resample::Resampler;
use crate::audio::{BLOCK_SAMPLES, SAMPLE_RATE};

/// Audio gardé d'avance pour le haut-parleur, en ms, au-delà du plus gros
/// appel de son rappel : couvre le rythme du thread de traitement (`POLL`)
/// et ses retards. Plus d'avance retarderait la voix d'autant (délai
/// bouche-oreille).
const OUTPUT_MARGIN_MS: u32 = 10;

/// Micro ouvert : échantillons à la fréquence du périphérique, convertis à
/// 48 kHz puis découpés en blocs de 10 ms.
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

    /// Lit tout ce que le rappel du micro a écrit.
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

/// Haut-parleur ouvert : trames stéréo de 48 kHz converties à sa
/// fréquence, canal par canal.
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

    /// Le haut-parleur doit toujours trouver de quoi remplir son prochain
    /// appel, mais pas davantage : chaque échantillon d'avance est du délai.
    pub(super) fn needs_more(&self) -> bool {
        self.link.queued() < self.link.period() + self.margin
    }

    /// Écrit une trame stéréo entrelacée.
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
