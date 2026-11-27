//! Annulation d'écho (F23) par le module de traitement audio de WebRTC
//! (AEC3, crate `webrtc-audio-processing`, compilé depuis les sources). Le
//! signal joué sert de référence pour retirer son écho du micro. Débrayable.

use webrtc_audio_processing::Processor;
use webrtc_audio_processing::config::{Config, EchoCanceller as Aec3, HighPassFilter};

use super::settings::Toggle;
use super::{AudioError, BLOCK_SAMPLES, SAMPLE_RATE};

/// Étage d'annulation d'écho, sur des blocs mono de 10 ms à 48 kHz.
pub(crate) struct EchoCanceller {
    processor: Processor,
    toggle: Toggle,
}

impl EchoCanceller {
    pub(crate) fn new(toggle: Toggle) -> Result<Self, AudioError> {
        let processor = Processor::new(SAMPLE_RATE).map_err(AudioError::echo)?;
        let mut canceller = Self { processor, toggle };
        canceller.set(toggle);
        Ok(canceller)
    }

    /// Active ou désactive l'annulation ; la réactiver repart d'un état
    /// neuf.
    pub(crate) fn set(&mut self, toggle: Toggle) {
        let config = match toggle {
            Toggle::On => Config {
                echo_canceller: Some(Aec3::default()),
                high_pass_filter: Some(HighPassFilter::default()),
                ..Config::default()
            },
            Toggle::Off => Config::default(),
        };
        if toggle != self.toggle {
            self.processor.reinitialize();
        }
        self.processor.set_config(config);
        self.toggle = toggle;
    }

    /// Signal joué (référence de l'écho), bloc de 10 ms.
    pub(crate) fn render(&mut self, block: &[f32; BLOCK_SAMPLES]) {
        if self.toggle == Toggle::Off {
            return;
        }
        if let Err(error) = self.processor.analyze_render_frame([&block[..]]) {
            tracing::debug!("annulation d'écho, référence : {error}");
        }
    }

    /// Retire l'écho d'un bloc de 10 ms du micro, en place.
    pub(crate) fn capture(&mut self, block: &mut [f32; BLOCK_SAMPLES]) {
        if self.toggle == Toggle::Off {
            return;
        }
        if let Err(error) = self.processor.process_capture_frame([&mut block[..]]) {
            tracing::debug!("annulation d'écho, micro : {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rms, white_noise};

    /// Simule un haut-parleur entendu par le micro : le micro capte la
    /// référence atténuée et retardée de 30 ms. Rend la valeur efficace du
    /// micro avant et après l'étage, sur la dernière seconde (sur quatre).
    fn echo_rms(toggle: Toggle) -> (f32, f32) {
        let mut canceller = EchoCanceller::new(toggle).unwrap();
        let reference = white_noise(0.3, 4 * 48_000, 5);
        let delay = 30 * 48;
        let microphone: Vec<f32> = (0..reference.len())
            .map(|index| index.checked_sub(delay).map_or(0.0, |i| reference[i] * 0.5))
            .collect();
        let mut output = Vec::new();
        for (played, heard) in reference
            .as_chunks::<BLOCK_SAMPLES>()
            .0
            .iter()
            .zip(microphone.as_chunks::<BLOCK_SAMPLES>().0)
        {
            canceller.render(played);
            let mut capture = *heard;
            canceller.capture(&mut capture);
            output.extend_from_slice(&capture);
        }
        let tail = 3 * 48_000;
        (rms(&microphone[tail..]), rms(&output[tail..]))
    }

    #[test]
    fn echo_of_the_reference_is_removed() {
        let (before, after) = echo_rms(Toggle::On);
        let reduction_db = 20.0 * (before / after).log10();
        assert!(reduction_db > 15.0, "réduction de {reduction_db} dB");
    }

    #[test]
    fn the_stage_can_be_bypassed() {
        let (before, after) = echo_rms(Toggle::Off);
        assert_eq!(before, after);
    }
}
