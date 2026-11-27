//! Chaîne d'émission, sans périphérique : blocs de 10 ms à 48 kHz en entrée,
//! trames Opus de 20 ms en sortie. Gain → annulation d'écho → réduction de
//! bruit → niveau et détection de voix → Opus. Seules les trames où l'on
//! parle, micro ouvert, sont encodées ; les autres laissent un trou dans la
//! numérotation (silence).

use disvoice_protocol::{Bitrate, SpeakingState};

use super::codec::VoiceEncoder;
use super::denoise::NoiseSuppressor;
use super::echo::EchoCanceller;
use super::gain::apply_gain;
use super::level::Level;
use super::settings::{AudioSettings, MicGain, MuteState, Toggle, VoiceThreshold};
use super::vad::VoiceDetector;
use super::{AudioError, BLOCK_SAMPLES, FRAME_SAMPLES, OutgoingFrame};

/// Résultat d'un bloc de 10 ms.
#[derive(Debug)]
pub(crate) struct BlockOutput {
    /// Niveau du micro après traitement (F20).
    pub(crate) level: Level,
    /// Début ou fin de parole (F25).
    pub(crate) speaking: Option<SpeakingState>,
    /// Trame à envoyer, à la fin d'une trame de 20 ms.
    pub(crate) frame: Option<OutgoingFrame>,
}

/// Chaîne d'émission.
pub(crate) struct CapturePipeline {
    gain: MicGain,
    echo: EchoCanceller,
    denoise: NoiseSuppressor,
    detector: VoiceDetector,
    encoder: VoiceEncoder,
    mute: MuteState,
    frame: [f32; FRAME_SAMPLES],
    filled: usize,
    /// La trame en cours contient-elle de la parole ?
    voiced: bool,
    /// Numéro de la trame en cours.
    sequence: u64,
}

impl CapturePipeline {
    pub(crate) fn new(settings: &AudioSettings, bitrate: Bitrate) -> Result<Self, AudioError> {
        Ok(Self {
            gain: settings.gain,
            echo: EchoCanceller::new(settings.echo_cancellation)?,
            denoise: NoiseSuppressor::new(settings.noise_suppression),
            detector: VoiceDetector::new(settings.threshold),
            encoder: VoiceEncoder::new(bitrate)?,
            mute: settings.mute,
            frame: [0.0; FRAME_SAMPLES],
            filled: 0,
            voiced: false,
            sequence: 0,
        })
    }

    pub(crate) fn set_gain(&mut self, gain: MicGain) {
        self.gain = gain;
    }

    pub(crate) fn set_threshold(&mut self, threshold: VoiceThreshold) {
        self.detector.set_threshold(threshold);
    }

    pub(crate) fn set_noise_suppression(&mut self, toggle: Toggle) {
        self.denoise.set(toggle);
    }

    pub(crate) fn set_echo_cancellation(&mut self, toggle: Toggle) {
        self.echo.set(toggle);
    }

    pub(crate) fn set_bitrate(&mut self, bitrate: Bitrate) -> Result<(), AudioError> {
        self.encoder.set_bitrate(bitrate)
    }

    /// Micro ou casque coupé (F21) : la parole s'arrête aussitôt.
    pub(crate) fn set_mute(&mut self, mute: MuteState) -> Option<SpeakingState> {
        self.mute = mute;
        if mute.transmits() {
            return None;
        }
        self.voiced = false;
        self.detector.silence()
    }

    /// Bloc de 10 ms joué par le haut-parleur : référence de l'écho.
    pub(crate) fn render(&mut self, block: &[f32; BLOCK_SAMPLES]) {
        self.echo.render(block);
    }

    /// Traite un bloc de 10 ms du micro.
    pub(crate) fn process(&mut self, mut block: [f32; BLOCK_SAMPLES]) -> BlockOutput {
        apply_gain(&mut block, self.gain);
        self.echo.capture(&mut block);
        self.denoise.process(&mut block);
        let level = Level::of(&block);
        let speaking = if self.mute.transmits() {
            self.detector.update(level)
        } else {
            self.detector.silence()
        };
        self.voiced |= self.detector.state() == SpeakingState::Speaking;
        self.frame[self.filled..self.filled + BLOCK_SAMPLES].copy_from_slice(&block);
        self.filled += BLOCK_SAMPLES;
        BlockOutput {
            level,
            speaking,
            frame: self.complete_frame(),
        }
    }

    /// Termine la trame de 20 ms si elle est pleine ; l'encode si l'on parle.
    fn complete_frame(&mut self) -> Option<OutgoingFrame> {
        if self.filled < FRAME_SAMPLES {
            return None;
        }
        self.filled = 0;
        let sequence = self.sequence;
        self.sequence += 1;
        let voiced = std::mem::take(&mut self.voiced);
        if !(voiced && self.mute.transmits()) {
            return None;
        }
        match self.encoder.encode(&self.frame) {
            Ok(packet) => Some(OutgoingFrame {
                sequence,
                payload: packet.to_vec(),
            }),
            Err(error) => {
                tracing::warn!("encodage de la voix : {error}");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests;
