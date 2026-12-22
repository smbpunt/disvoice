//! The running audio chain, with what it was last told.

use disvoice_protocol::{Bitrate, ChannelId, SpeakingState};
use tokio::sync::watch;

use crate::audio::{AdminMute, AudioEngine, Level, MicTestPhase, NoiseStatus, UnheardSettings};
use crate::servers::ServerId;

/// Running audio chain.
pub(super) struct Running {
    pub(super) engine: AudioEngine,
    pub(super) bitrate: Bitrate,
    /// Cut by an admin applied at the microphone gate (F108).
    pub(super) admin_mute: AdminMute,
    pub(super) speaking: watch::Receiver<SpeakingState>,
    pub(super) level: watch::Receiver<Level>,
    pub(super) mic_test: watch::Receiver<MicTestPhase>,
    pub(super) noise: watch::Receiver<NoiseStatus>,
    pub(super) unheard: watch::Receiver<u64>,
    /// Last sent to the engine (F442, F444).
    pub(super) watched: Watched,
}

/// What is watched, and in which voice channel.
pub(super) type Watched = (UnheardSettings, Option<(ServerId, ChannelId)>);

impl Running {
    pub(super) fn new(
        engine: AudioEngine,
        bitrate: Bitrate,
        admin_mute: AdminMute,
        watched: Watched,
    ) -> Self {
        Self {
            speaking: engine.speaking(),
            level: engine.level(),
            mic_test: engine.mic_test(),
            noise: engine.noise_status(),
            unheard: engine.unheard(),
            watched,
            engine,
            bitrate,
            admin_mute,
        }
    }
}
