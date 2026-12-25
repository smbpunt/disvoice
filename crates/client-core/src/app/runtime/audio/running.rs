//! The running audio chain, with what it was last told.

use disvoice_protocol::{Bitrate, ChannelId, SpeakingState};
use tokio::sync::watch;

use crate::app::model::AudioPlan;
use crate::audio::{
    AdminMute, AudioEngine, AudioError, AudioSettings, Duck, HeardShares, Level, LevelDisplay,
    MicTestPhase, NoiseStatus, PriorityRight, PriorityVoice, UnheardSettings,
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
    /// Whom a priority speaker lowers, as last sent (F433).
    pub(super) duck: Duck,
    /// Shares heard, as last sent (F463); none at first.
    shares: HeardShares,
    /// Is the microphone level shown, as last sent; shown at first.
    level_display: LevelDisplay,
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
    /// Chain just started on `plan`; tells it what its start does not take. A
    /// chain already stopped has no consequence: the next turn sees it.
    pub(super) fn new(engine: AudioEngine, plan: AudioPlan) -> Self {
        let mut running = Self {
            speaking: engine.speaking(),
            level: engine.level(),
            mic_test: engine.mic_test(),
            noise: engine.noise_status(),
            unheard: engine.unheard(),
            priority: engine.priority_voice(),
            watched: (plan.unheard, plan.channel),
            engine,
            bitrate: plan.bitrate,
            admin_mute: plan.admin_mute.unwrap_or_default(),
            priority_right: plan.priority_right,
            duck: plan.duck,
            shares: HeardShares::default(),
            level_display: LevelDisplay::Shown,
        };
        let engine = &running.engine;
        let told = engine
            .set_priority_right(running.priority_right)
            .and_then(|()| engine.set_unheard(plan.unheard))
            .and_then(|()| engine.set_duck(running.duck.clone()))
            .and_then(|()| running.hear(plan.shares))
            .and_then(|()| running.show_level(plan.level));
        if let Err(error) = told {
            tracing::debug!("start of the audio chain: {error}");
        }
        running
    }

    /// Shares heard from now on (F463).
    pub(super) fn hear(&mut self, shares: HeardShares) -> Result<(), AudioError> {
        if shares != self.shares {
            self.engine.set_shares(shares.clone())?;
            self.shares = shares;
        }
        Ok(())
    }

    /// Is the microphone level shown from now on (F20)?
    pub(super) fn show_level(&mut self, level: LevelDisplay) -> Result<(), AudioError> {
        if level != self.level_display {
            self.engine.set_level_display(level)?;
            self.level_display = level;
        }
        Ok(())
    }

    /// Sends the engine what the plan changes, devices aside.
    pub(super) fn follow(&mut self, plan: &AudioPlan) -> Result<(), AudioError> {
        apply_values(&mut self.engine, &plan.settings)?;
        if plan.bitrate != self.bitrate {
            self.engine.set_bitrate(plan.bitrate)?;
            self.bitrate = plan.bitrate;
        }
        if let Some(admin_mute) = plan.admin_mute
            && admin_mute != self.admin_mute
        {
            self.engine.set_admin_mute(admin_mute)?;
            self.admin_mute = admin_mute;
        }
        if plan.priority_right != self.priority_right {
            self.engine.set_priority_right(plan.priority_right)?;
            self.priority_right = plan.priority_right;
        }
        if plan.duck != self.duck {
            self.engine.set_duck(plan.duck.clone())?;
            self.duck = plan.duck.clone();
        }
        self.hear(plan.shares.clone())?;
        self.show_level(plan.level)?;
        let (unheard, channel) = self.watched;
        if plan.unheard != unheard {
            self.engine.set_unheard(plan.unheard)?;
        }
        if plan.channel != channel {
            self.engine.channel_changed()?;
        }
        self.watched = (plan.unheard, plan.channel);
        Ok(())
    }
}

/// Instant settings: gain, threshold, processing, activation mode,
/// microphone and headset, volumes of the voices, interface sounds.
fn apply_values(engine: &mut AudioEngine, wanted: &AudioSettings) -> Result<(), AudioError> {
    let current = engine.settings().clone();
    if wanted.gain != current.gain {
        engine.set_gain(wanted.gain)?;
    }
    if wanted.threshold != current.threshold {
        engine.set_threshold(wanted.threshold)?;
    }
    if wanted.noise_reduction != current.noise_reduction {
        engine.set_noise_reduction(wanted.noise_reduction)?;
    }
    if wanted.activation != current.activation {
        engine.set_activation(wanted.activation)?;
    }
    if wanted.echo_cancellation != current.echo_cancellation {
        engine.set_echo_cancellation(wanted.echo_cancellation)?;
    }
    if wanted.mute != current.mute {
        engine.set_mute(wanted.mute)?;
    }
    if wanted.user_volumes != current.user_volumes {
        engine.set_user_volumes(wanted.user_volumes.clone())?;
    }
    if wanted.cue_volume != current.cue_volume {
        engine.set_cue_volume(wanted.cue_volume)?;
    }
    Ok(())
}
