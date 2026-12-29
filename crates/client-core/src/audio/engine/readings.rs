//! What the running chain publishes, each value followed by its own channel.

use disvoice_protocol::SpeakingState;
use tokio::sync::watch;

use super::AudioEngine;
use crate::audio::gate::PriorityVoice;
use crate::audio::mic_test::MicTestPhase;
use crate::audio::{Level, NoiseStatus};

impl AudioEngine {
    /// Microphone level after processing, updated every 10 ms (F20).
    pub fn level(&self) -> watch::Receiver<Level> {
        self.level.clone()
    }

    /// Are we speaking? Each change is to be sent to the server through
    /// [`crate::Connection::set_speaking`] (F25).
    pub fn speaking(&self) -> watch::Receiver<SpeakingState> {
        self.speaking.clone()
    }

    /// Microphone test step (F127).
    pub(crate) fn mic_test(&self) -> watch::Receiver<MicTestPhase> {
        self.mic_test.clone()
    }

    /// State of the noise reduction: "Advanced" unavailable and why (F126).
    pub(crate) fn noise_status(&self) -> watch::Receiver<NoiseStatus> {
        self.noise.clone()
    }

    /// Alerts "nobody hears you" given so far (F443): each change is one, for
    /// the interface alone (F447).
    pub(crate) fn unheard(&self) -> watch::Receiver<u64> {
        self.unheard.clone()
    }

    /// Does my voice go out with priority, opened by its key (F430)? Each
    /// change is to be told to the voice's server.
    pub(crate) fn priority_voice(&self) -> watch::Receiver<PriorityVoice> {
        self.priority.clone()
    }
}
