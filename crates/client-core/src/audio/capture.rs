//! Transmit chain, without device: 10 ms blocks at 48 kHz in,
//! 20 ms Opus frames out. Gain → echo cancellation → noise
//! reduction → level → microphone gate (voice detection or push-to-talk) →
//! Opus. Only the frames where one speaks, gate open, are encoded; the
//! others leave a gap in the numbering (silence). The microphone test
//! (F127) records the processed voice here, gate closed.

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

/// Result of a 10 ms block.
#[derive(Debug)]
pub(crate) struct BlockOutput {
    /// Microphone level after processing (F20).
    pub(crate) level: Level,
    /// Start or end of speech (F25).
    pub(crate) speaking: Option<SpeakingState>,
    /// Frame to send, at the end of a 20 ms frame.
    pub(crate) frame: Option<OutgoingFrame>,
}

/// Transmit chain.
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
    /// Does the current frame contain speech?
    voiced: bool,
    /// Number of the current frame.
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

    /// State of the noise reduction, for the interface (F126).
    pub(crate) fn noise_status(&self) -> NoiseStatus {
        self.denoise.status()
    }

    /// Replaces the noise reduction stage (tests with fake reducers).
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

    /// Microphone or headset muted (F21): speech stops immediately.
    pub(crate) fn set_mute(&mut self, mute: MuteState) -> Option<SpeakingState> {
        self.gate.set_mute(mute);
        self.close_if_blocked()
    }

    /// Microphone muted by an admin (F102, F108): speech stops immediately.
    pub(crate) fn set_admin_mute(&mut self, admin: AdminMute) -> Option<SpeakingState> {
        self.gate.set_admin(admin);
        self.close_if_blocked()
    }

    /// Voice activation or push-to-talk (F99); the new mode decides from
    /// the next block.
    pub(crate) fn set_activation(&mut self, activation: Activation) {
        self.gate.set_activation(activation);
    }

    /// Microphone test (F127): the gate stays closed as long as it lasts.
    pub(crate) fn mic_test(&mut self, action: MicTestAction) -> Option<SpeakingState> {
        self.mic_test.apply(action);
        self.sync_testing()
    }

    pub(crate) fn mic_test_phase(&self) -> MicTestPhase {
        self.mic_test.phase()
    }

    /// Adds the microphone test playback to a played frame.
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

    /// Priority cut: the current frame will not go out.
    fn close_if_blocked(&mut self) -> Option<SpeakingState> {
        if !self.gate.blocked() {
            return None;
        }
        self.voiced = false;
        self.detector.silence()
    }

    /// 10 ms block played by the speaker: echo reference.
    pub(crate) fn render(&mut self, block: &[f32; BLOCK_SAMPLES]) {
        self.echo.render(block);
    }

    /// Processes a 10 ms block from the microphone, the push-to-talk key being
    /// in `key`.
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

    /// Finishes the 20 ms frame if it is full; encodes it if one is speaking.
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
                tracing::warn!("voice encoding: {error}");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests;
