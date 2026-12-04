//! Chaîne d'émission, sans périphérique : blocs de 10 ms à 48 kHz en entrée,
//! trames Opus de 20 ms en sortie. Gain → annulation d'écho → réduction de
//! bruit → niveau → porte du micro (détection de voix ou push-to-talk) →
//! Opus. Seules les trames où l'on parle, porte ouverte, sont encodées ; les
//! autres laissent un trou dans la numérotation (silence). Le test du micro
//! (F127) enregistre ici la voix traitée, porte fermée.

use disvoice_protocol::{Bitrate, SpeakingState};

use super::codec::VoiceEncoder;
use super::denoise::{NoiseStage, NoiseStatus};
use super::echo::EchoCanceller;
use super::gain::apply_gain;
use super::gate::{AdminMute, MicGate, Testing, Transmit};
use super::level::Level;
use super::mic_test::{MicTest, MicTestAction, MicTestPhase};
use super::settings::{
    Activation, AudioSettings, MicGain, MuteState, NoiseReduction, Toggle, VoiceThreshold,
};
use super::vad::VoiceDetector;
use super::{AudioError, BLOCK_SAMPLES, FRAME_SAMPLES, OutgoingFrame};
use crate::input::KeyPosition;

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
    denoise: NoiseStage,
    gate: MicGate,
    detector: VoiceDetector,
    encoder: VoiceEncoder,
    mic_test: MicTest,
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
            denoise: NoiseStage::new(settings.noise_reduction),
            gate: MicGate::new(settings.activation, settings.mute),
            detector: VoiceDetector::new(settings.threshold),
            encoder: VoiceEncoder::new(bitrate)?,
            mic_test: MicTest::default(),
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

    pub(crate) fn set_noise_reduction(&mut self, level: NoiseReduction) {
        self.denoise.set(level);
    }

    /// État de la réduction de bruit, pour l'interface (F126).
    pub(crate) fn noise_status(&self) -> NoiseStatus {
        self.denoise.status()
    }

    /// Remplace l'étage de réduction de bruit (tests à faux réducteurs).
    #[cfg(all(test, feature = "deepfilter"))]
    pub(crate) fn replace_noise_stage(&mut self, stage: NoiseStage) {
        self.denoise = stage;
    }

    pub(crate) fn set_echo_cancellation(&mut self, toggle: Toggle) {
        self.echo.set(toggle);
    }

    pub(crate) fn set_bitrate(&mut self, bitrate: Bitrate) -> Result<(), AudioError> {
        self.encoder.set_bitrate(bitrate)
    }

    /// Micro ou casque coupé (F21) : la parole s'arrête aussitôt.
    pub(crate) fn set_mute(&mut self, mute: MuteState) -> Option<SpeakingState> {
        self.gate.set_mute(mute);
        self.close_if_blocked()
    }

    /// Micro coupé par un admin (F102, F108) : la parole s'arrête aussitôt.
    pub(crate) fn set_admin_mute(&mut self, admin: AdminMute) -> Option<SpeakingState> {
        self.gate.set_admin(admin);
        self.close_if_blocked()
    }

    /// Activation vocale ou push-to-talk (F99) ; le nouveau mode décide dès
    /// le bloc suivant.
    pub(crate) fn set_activation(&mut self, activation: Activation) {
        self.gate.set_activation(activation);
    }

    /// Test du micro (F127) : la porte reste fermée tant qu'il dure.
    pub(crate) fn mic_test(&mut self, action: MicTestAction) -> Option<SpeakingState> {
        self.mic_test.apply(action);
        self.sync_testing()
    }

    pub(crate) fn mic_test_phase(&self) -> MicTestPhase {
        self.mic_test.phase()
    }

    /// Ajoute la relecture du test du micro à une trame jouée.
    pub(crate) fn replay_into(&mut self, frame: &mut [f32; FRAME_SAMPLES]) {
        self.mic_test.replay_into(frame);
        self.sync_testing();
    }

    fn sync_testing(&mut self) -> Option<SpeakingState> {
        let testing = match self.mic_test.phase() {
            MicTestPhase::Idle => Testing::Off,
            MicTestPhase::Recording | MicTestPhase::Playing => Testing::On,
        };
        self.gate.set_testing(testing);
        self.close_if_blocked()
    }

    /// Coupure prioritaire : la trame en cours ne partira pas.
    fn close_if_blocked(&mut self) -> Option<SpeakingState> {
        if !self.gate.blocked() {
            return None;
        }
        self.voiced = false;
        self.detector.silence()
    }

    /// Bloc de 10 ms joué par le haut-parleur : référence de l'écho.
    pub(crate) fn render(&mut self, block: &[f32; BLOCK_SAMPLES]) {
        self.echo.render(block);
    }

    /// Traite un bloc de 10 ms du micro, la touche de push-to-talk étant
    /// dans `key`.
    pub(crate) fn process(
        &mut self,
        mut block: [f32; BLOCK_SAMPLES],
        key: KeyPosition,
    ) -> BlockOutput {
        apply_gain(&mut block, self.gain);
        self.echo.capture(&mut block);
        self.denoise.process(&mut block);
        self.mic_test.record(&block);
        let level = Level::of(&block);
        let transmit = self.gate.update(key);
        let speaking = match transmit {
            Transmit::Closed => self.detector.silence(),
            Transmit::ByVoice => self.detector.update(level),
            Transmit::Open => self.detector.speak(),
        };
        self.voiced |= self.detector.state() == SpeakingState::Speaking;
        self.frame[self.filled..self.filled + BLOCK_SAMPLES].copy_from_slice(&block);
        self.filled += BLOCK_SAMPLES;
        BlockOutput {
            level,
            speaking,
            frame: self.complete_frame(transmit),
        }
    }

    /// Termine la trame de 20 ms si elle est pleine ; l'encode si l'on parle.
    fn complete_frame(&mut self, transmit: Transmit) -> Option<OutgoingFrame> {
        if self.filled < FRAME_SAMPLES {
            return None;
        }
        self.filled = 0;
        let sequence = self.sequence;
        self.sequence += 1;
        let voiced = std::mem::take(&mut self.voiced);
        if !voiced || transmit == Transmit::Closed {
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
