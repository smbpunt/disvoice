//! Transmit chain, without device: 10 ms blocks at 48 kHz in,
//! 20 ms Opus frames out. Gain → echo cancellation → noise
//! reduction → level → microphone gate (voice detection, push-to-talk or
//! priority speaker key) → Opus. Only the frames where one speaks, gate open, are encoded; the
//! others leave a gap in the numbering (silence). The microphone test
//! (F127) records the processed voice here, gate closed.
//!
//! When the gate opens, nothing captured before goes out (F447): the current
//! frame is emptied, noise reduction forgets what it heard, and
//! [`Reopening`] rejects what the stages still hold back.
//!
//! Headset muted, the processing rests ([`rest`]).

use disvoice_protocol::{Bitrate, SpeakingState};

use super::codec::VoiceEncoder;
use super::denoise::{NoiseStage, NoiseStatus};
use super::echo::EchoCanceller;
use super::gain::apply_gain;
use super::gate::{
    AdminMute, AnnouncedCut, MicGate, Opening, PriorityRight, PriorityVoice, Testing, Transmit,
};
use super::level::{Level, LevelDisplay};
use super::mic_test::{MicTest, MicTestAction, MicTestPhase};
use super::reopen::{CapturedBlock, Reopening};
use super::settings::{
    Activation, AudioSettings, MicGain, MuteState, NoiseReduction, Toggle, VoiceThreshold,
};
use super::unheard::{Unheard, UnheardDetector, UnheardSettings};
use super::vad::VoiceDetector;
use super::{AudioError, BLOCK_SAMPLES, FRAME_SAMPLES, OutgoingFrame};
use crate::input::KeyPosition;
use rest::Rest;

/// Result of a 10 ms block.
#[derive(Debug)]
pub(crate) struct BlockOutput {
    /// Microphone level after processing (F20).
    pub(crate) level: Level,
    /// Start or end of speech (F25).
    pub(crate) speaking: Option<SpeakingState>,
    /// Frame to send, at the end of a 20 ms frame.
    pub(crate) frame: Option<OutgoingFrame>,
    /// One speaks and nobody hears (F443): never leaves the machine.
    pub(crate) unheard: Option<Unheard>,
}

/// Transmit chain.
pub(crate) struct CapturePipeline {
    gain: MicGain,
    echo: EchoCanceller,
    denoise: NoiseStage,
    gate: MicGate,
    detector: VoiceDetector,
    /// Listens to the closed microphone, apart from `detector`.
    unheard: UnheardDetector,
    encoder: VoiceEncoder,
    mic_test: MicTest,
    reopening: Reopening,
    rest: Rest,
    frame: [f32; FRAME_SAMPLES],
    filled: usize,
    /// Does the current frame contain speech?
    voiced: bool,
    /// Does the current frame hold sound that may go out?
    fresh: bool,
    /// Number of the current frame.
    sequence: u64,
    /// Leaves out the rejection at the opening, to check that the tests
    /// would see what it throws away.
    #[cfg(test)]
    pub(crate) without_rejection: bool,
}

impl CapturePipeline {
    /// Chain with its settings and the cut by an admin already known: closed
    /// from the first block if it must be.
    pub(crate) fn new(
        settings: &AudioSettings,
        admin: AdminMute,
        bitrate: Bitrate,
    ) -> Result<Self, AudioError> {
        Ok(Self {
            gain: settings.gain,
            echo: EchoCanceller::new(settings.echo_cancellation)?,
            denoise: NoiseStage::new(settings.noise_reduction),
            gate: MicGate::new(settings.activation, settings.mute, admin),
            detector: VoiceDetector::new(settings.threshold),
            unheard: UnheardDetector::new(settings.threshold),
            encoder: VoiceEncoder::new(bitrate)?,
            mic_test: MicTest::default(),
            reopening: Reopening::default(),
            rest: Rest::new(),
            frame: [0.0; FRAME_SAMPLES],
            filled: 0,
            voiced: false,
            fresh: false,
            sequence: 0,
            #[cfg(test)]
            without_rejection: false,
        })
    }

    pub(crate) fn set_gain(&mut self, gain: MicGain) {
        self.gain = gain;
    }

    pub(crate) fn set_threshold(&mut self, threshold: VoiceThreshold) {
        self.detector.set_threshold(threshold);
        self.unheard.set_threshold(threshold);
    }

    /// When to watch for a voice that nobody hears (F442, F446).
    pub(crate) fn set_unheard(&mut self, settings: UnheardSettings) {
        self.unheard.set(settings);
    }

    /// Is the microphone level shown (F20)?
    pub(crate) fn set_level_display(&mut self, level: LevelDisplay) {
        self.rest.set_level_display(level);
    }

    /// Another voice channel: microphone closed or not, a new cut (F444).
    pub(crate) fn change_channel(&mut self) {
        self.unheard.new_cut();
    }

    pub(crate) fn set_noise_reduction(&mut self, level: NoiseReduction) {
        self.denoise.set(level);
    }

    /// State of the noise reduction, for the interface (F126).
    pub(crate) fn noise_status(&self) -> NoiseStatus {
        self.denoise.status()
    }

    /// Noise reduction applied to the last block.
    #[cfg(test)]
    pub(crate) fn applied_level(&self) -> NoiseReduction {
        self.denoise.applied()
    }

    /// Is the "Advanced" reducer built?
    #[cfg(all(test, feature = "deepfilter"))]
    pub(crate) fn advanced_ready(&mut self) -> bool {
        self.denoise.advanced_ready()
    }

    /// Replaces the noise reduction stage (tests with fake reducers).
    #[cfg(test)]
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

    /// Cut announced by whoever saw it coming (F447): closed at once, until
    /// its result arrives.
    pub(crate) fn set_announced_cut(&mut self, announced: AnnouncedCut) -> Option<SpeakingState> {
        self.gate.set_announced(announced);
        self.close_if_blocked()
    }

    /// Position of the push-to-talk key (F102).
    pub(crate) fn set_push_to_talk(&mut self, key: KeyPosition) {
        self.gate.set_push_to_talk(key);
    }

    /// Position of the priority speaker key (F430).
    pub(crate) fn set_priority_speaker(&mut self, key: KeyPosition) {
        self.gate.set_priority_speaker(key);
    }

    /// May the priority speaker key open the microphone (F431)?
    pub(crate) fn set_priority_right(&mut self, right: PriorityRight) {
        self.gate.set_priority_right(right);
    }

    /// Loss of that right announced by whoever saw it coming (F447).
    pub(crate) fn set_priority_loss(&mut self, announced: AnnouncedCut) {
        self.gate.set_priority_loss(announced);
    }

    /// The microphone has delivered nothing for as long as the keys are held
    /// after their release: they hold it open no more.
    pub(crate) fn end_holds(&mut self) {
        self.gate.end_holds();
    }

    /// Does my voice go out with priority, for the server (F430)?
    pub(crate) fn priority_voice(&self) -> PriorityVoice {
        self.gate.priority_voice()
    }

    /// New microphone: open, its first sound is that of an opening (F447).
    pub(crate) fn restart(&mut self) {
        self.gate.restart();
    }

    /// To call before each batch of blocks, all the changes of state applied:
    /// if the microphone has opened since the last call, empties the chain of
    /// what was captured before. The caller must then mark, in the blocks
    /// that follow, what precedes this instant.
    pub(crate) fn take_opening(&mut self) -> Option<Opening> {
        let opening = self.gate.take_opening()?;
        #[cfg(test)]
        if self.without_rejection {
            return None;
        }
        self.frame.fill(0.0);
        self.voiced = false;
        self.fresh = false;
        self.denoise.forget();
        if let Err(error) = self.encoder.reset() {
            tracing::warn!("voice encoder: {error}");
        }
        self.reopening.open();
        Some(opening)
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
        self.rest.played(block);
        if self.at_rest() {
            self.echo.skip_render();
        } else {
            self.echo.render(block);
        }
    }

    /// Takes a 10 ms block from the microphone; at rest, it only counts.
    pub(crate) fn process(&mut self, captured: CapturedBlock) -> BlockOutput {
        let (mut block, rejected) = if self.at_rest() {
            self.echo.skip_capture();
            ([0.0; BLOCK_SAMPLES], BLOCK_SAMPLES)
        } else {
            self.treat(captured)
        };
        let level = Level::of(&block);
        let transmit = self.gate.next_block();
        let unheard = self.listen_closed(level, transmit);
        let speaking = match transmit {
            Transmit::Closed => self.detector.silence(),
            Transmit::ByVoice => self.detector.update(level),
            Transmit::Open => self.detector.speak(),
            Transmit::Priority => self.detector.speak_over(level),
        };
        self.voiced |= self.detector.state() == SpeakingState::Speaking;
        block[..rejected].fill(0.0);
        self.fresh |= rejected < BLOCK_SAMPLES;
        self.frame[self.filled..self.filled + BLOCK_SAMPLES].copy_from_slice(&block);
        self.filled += BLOCK_SAMPLES;
        BlockOutput {
            level,
            speaking,
            frame: self.complete_frame(transmit),
            unheard,
        }
    }

    /// Gain, echo cancellation, noise reduction, microphone test: the block as
    /// it may go out, and its first samples that must not.
    fn treat(&mut self, captured: CapturedBlock) -> ([f32; BLOCK_SAMPLES], usize) {
        let CapturedBlock {
            samples: mut block,
            stale,
        } = captured;
        apply_gain(&mut block, self.gain);
        self.echo.capture(&mut block);
        self.reopening.enter(&mut block, stale, self.echo.delay());
        self.denoise.process(&mut block);
        let rejected = self
            .reopening
            .leave(self.echo.delay() + self.denoise.delay());
        self.mic_test.record(&block);
        (block, rejected)
    }

    /// Listens to a voice that nobody hears. Its result goes nowhere but to
    /// the interface: neither to the speech state nor to the frame.
    fn listen_closed(&mut self, level: Level, transmit: Transmit) -> Option<Unheard> {
        if self.gate.take_new_cut().is_some() {
            self.unheard.new_cut();
        }
        let silenced = match transmit {
            Transmit::Closed => self.gate.silenced(),
            Transmit::ByVoice | Transmit::Open | Transmit::Priority => None,
        };
        self.unheard.block(level, silenced)
    }

    /// Finishes the 20 ms frame if it is full; encodes it if one is speaking.
    fn complete_frame(&mut self, transmit: Transmit) -> Option<OutgoingFrame> {
        if self.filled < FRAME_SAMPLES {
            return None;
        }
        self.filled = 0;
        let sequence = self.sequence;
        self.sequence += 1;
        let voiced = std::mem::take(&mut self.voiced) & std::mem::take(&mut self.fresh);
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

mod rest;
#[cfg(test)]
mod tests;
