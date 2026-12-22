//! The running audio chain, with what it was last told.

use disvoice_protocol::{Bitrate, ChannelId, SpeakingState};
use tokio::sync::watch;

use crate::audio::{
    AdminMute, AudioEngine, Level, MicTestPhase, NoiseStatus, PriorityRight, PriorityVoice,
    UnheardSettings,
};
use crate::servers::ServerId;

/// Running audio chain.
pub(super) struct Running {
    pub(super) engine: AudioEngine,
    pub(super) bitrate: Bitrate,
    /// Cut by an admin applied at the microphone gate (F108).
    pub(super) admin_mute: AdminMute,
    /// Right applied to the priority speaker key (F431).
    pub(super) priority_right: PriorityRight,
    pub(super) speaking: watch::Receiver<SpeakingState>,
    pub(super) level: watch::Receiver<Level>,
    pub(super) mic_test: watch::Receiver<MicTestPhase>,
    pub(super) noise: watch::Receiver<NoiseStatus>,
    pub(super) unheard: watch::Receiver<u64>,
    pub(super) priority: watch::Receiver<PriorityVoice>,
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
        priority_right: PriorityRight,
        watched: Watched,
    ) -> Self {
        Self {
            speaking: engine.speaking(),
            level: engine.level(),
            mic_test: engine.mic_test(),
            noise: engine.noise_status(),
            unheard: engine.unheard(),
            priority: engine.priority_voice(),
            watched,
            engine,
            bitrate,
            admin_mute,
            priority_right,
        }
    }
}
