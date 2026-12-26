//! Audio chain control: the model says what it must do
//! ([`AudioPlan`]), this module starts it, stops it or applies the
//! differences to it. Thin layer around [`AudioEngine`]. It also passes
//! the interface sounds decided by the model (F58, F115), the microphone test
//! (F127), the cut by an admin (F108), the right to speak with priority
//! (F431) and whom a priority speaker lowers (F433), and gives it the state of
//! the keys that open the microphone.

mod running;

use std::sync::Arc;

use disvoice_protocol::SpeakingState;

use self::running::Running;
use super::bridge::VoiceBridge;
use crate::app::model::AudioPlan;
use crate::audio::{
    AudioEngine, AudioError, AudioSettings, CueKind, DeviceChoice, Devices, Level, LoneCue,
    MicKeys, MicTestAction, MicTestPhase, NoiseStatus, PriorityVoice,
};

/// What happened during a conformance pass.
#[derive(Debug)]
pub(super) enum AudioReport {
    /// The chain has just stopped.
    Stopped,
    /// Start or setting impossible.
    Failed(AudioError),
    /// The requested device does not open: these stay in service.
    DeviceRefused {
        input: DeviceChoice,
        output: DeviceChoice,
        error: AudioError,
    },
}

/// Change published by the running chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AudioEvent {
    /// Start or end of speech (F25).
    Speaking(SpeakingState),
    /// Start or end of my priority voice, opened by its key (F430).
    Priority(PriorityVoice),
    /// Microphone test step (F127).
    MicTest(MicTestPhase),
    /// "Advanced" unavailable, or available again as chosen (F126).
    Noise(NoiseStatus),
    /// I speak and nobody hears me (F443): for the interface alone, never for
    /// a server (F447).
    Unheard,
}

/// System devices, to which we return on failure.
const SYSTEM_DEFAULT: (DeviceChoice, DeviceChoice) =
    (DeviceChoice::SystemDefault, DeviceChoice::SystemDefault);

/// Audio chain, started only when the model asks.
pub(super) struct AudioDriver {
    devices: Arc<Devices>,
    /// Keys that open the microphone, written by the system listener.
    keys: MicKeys,
    running: Option<Running>,
    /// Devices whose start failed: no new attempt as long as
    /// they stay requested.
    refused: Option<(DeviceChoice, DeviceChoice)>,
    /// Sound requested before the chain starts (arrival in a channel),
    /// played as soon as it runs.
    pending_cue: Option<CueKind>,
    /// Sound played outside voice (mention, admin action, switch), only
    /// one at a time (F115, F135, F137).
    lone_cue: LoneCue,
}

impl AudioDriver {
    pub(super) fn new(devices: Arc<Devices>, keys: MicKeys) -> Self {
        Self {
            devices,
            keys,
            running: None,
            refused: None,
            pending_cue: None,
            lone_cue: LoneCue::default(),
        }
    }

    /// Interface sound (F58, F115, F135 to F137): played right away if the
    /// chain runs, after giving it the microphone and headset state
    /// already chosen (`settings`): "Headset restored" must not fall
    /// on a still-muted headset. Otherwise, arrival in a channel (and
    /// leaving) waits for its start, and any other sound is played alone on the
    /// chosen output.
    pub(super) fn cue(&mut self, kind: CueKind, settings: &AudioSettings) {
        match (self.running.as_mut(), kind) {
            (Some(running), _) => {
                if settings.mute != running.engine.settings().mute
                    && let Err(error) = running.engine.set_mute(settings.mute)
                {
                    tracing::debug!("microphone and headset: {error}");
                }
                play_cue(&running.engine, kind);
            }
            (None, CueKind::Joined | CueKind::Left) => self.pending_cue = Some(kind),
            (
                None,
                CueKind::Mention
                | CueKind::MovedIn
                | CueKind::MovedOut
                | CueKind::AdminMuted
                | CueKind::AdminUnmuted
                | CueKind::Removed
                | CueKind::Kicked
                | CueKind::Banned
                | CueKind::ShareStarted
                | CueKind::ShareStoppedByAdmin
                | CueKind::WebcamStarted
                | CueKind::VideoLaunched
                | CueKind::Promoted
                | CueKind::Demoted
                | CueKind::MicMuted
                | CueKind::MicUnmuted
                | CueKind::Deafened
                | CueKind::Undeafened
                | CueKind::ProfileModerated
                | CueKind::DirectMessage
                | CueKind::Message
                | CueKind::Unheard,
            ) => self.play_alone(kind, settings),
        }
    }

    /// "Listen" (F359): the sound once, at the chosen volume, on the chosen
    /// output, whatever the switches and the status. In voice, through the
    /// audio chain; otherwise alone, even arrival and departure.
    pub(super) fn listen(&mut self, kind: CueKind, settings: &AudioSettings) {
        match self.running.as_ref() {
            Some(running) => play_cue(&running.engine, kind),
            None => self.play_alone(kind, settings),
        }
    }

    /// Sound played alone on the chosen output; a sound is already
    /// playing: this one is dropped.
    fn play_alone(&self, kind: CueKind, settings: &AudioSettings) {
        self.lone_cue.play(
            Arc::clone(&self.devices),
            settings.output.clone(),
            settings.cue_volume,
            kind,
        );
    }

    /// Devices, to enumerate them (F22).
    pub(super) fn devices(&self) -> &Arc<Devices> {
        &self.devices
    }

    /// Brings the chain into conformance with the plan.
    pub(super) async fn reconcile(
        &mut self,
        plan: Option<AudioPlan>,
        bridge: &mut VoiceBridge,
    ) -> Option<AudioReport> {
        match (plan, self.running.is_some()) {
            (None, true) => self.finish(bridge),
            (None, false) => {
                self.refused = None;
                self.pending_cue = None;
                None
            }
            (Some(plan), false) => self.start(plan, bridge).await,
            (Some(plan), true) => self.update(plan, bridge).await,
        }
    }

    /// Stops the chain, if there is one.
    pub(super) async fn stop(&mut self, bridge: &mut VoiceBridge) -> Option<AudioReport> {
        let running = self.running.take()?;
        bridge.detach();
        running.engine.stop().await;
        Some(AudioReport::Stopped)
    }

    /// The chain is no longer needed (voice left): nothing goes out right
    /// away, but the output stays open while the leaving sound
    /// plays in full (F58). Without waiting: the engine keeps
    /// following the interface in the meantime.
    fn finish(&mut self, bridge: &mut VoiceBridge) -> Option<AudioReport> {
        let running = self.running.take()?;
        bridge.detach();
        tokio::spawn(running.engine.finish());
        Some(AudioReport::Stopped)
    }

    /// Next start or end of speech (F25) or of priority (F430), next microphone test
    /// step (F127) or noise reduction state change (F126);
    /// never leads to the stop.
    pub(super) async fn next_event(&mut self) -> AudioEvent {
        let Some(Running {
            speaking,
            mic_test,
            noise,
            unheard,
            priority,
            ..
        }) = self.running.as_mut()
        else {
            return std::future::pending().await;
        };
        tokio::select! {
            // An alert is judged on whether I am heard now (F442): an opening
            // or a closing published before it is told first.
            biased;
            Ok(()) = speaking.changed() => AudioEvent::Speaking(*speaking.borrow_and_update()),
            Ok(()) = priority.changed() => AudioEvent::Priority(*priority.borrow_and_update()),
            Ok(()) = mic_test.changed() => AudioEvent::MicTest(*mic_test.borrow_and_update()),
            Ok(()) = noise.changed() => AudioEvent::Noise(*noise.borrow_and_update()),
            Ok(()) = unheard.changed() => {
                unheard.borrow_and_update();
                AudioEvent::Unheard
            }
            else => std::future::pending().await,
        }
    }

    /// Starts or stops the microphone test (F127); without a running chain,
    /// nothing to test.
    pub(super) fn mic_test(&self, action: MicTestAction) {
        if let Some(running) = self.running.as_ref()
            && let Err(error) = running.engine.drive_mic_test(action)
        {
            tracing::debug!("microphone test: {error}");
        }
    }

    /// Current microphone level (F20).
    pub(super) fn level(&self) -> Option<Level> {
        self.running.as_ref().map(|running| *running.level.borrow())
    }

    async fn start(&mut self, plan: AudioPlan, bridge: &mut VoiceBridge) -> Option<AudioReport> {
        let wanted = (plan.settings.input.clone(), plan.settings.output.clone());
        // Headset muted since the sound was accepted: it is dropped, as
        // the one in progress would be (F138).
        let cue = self
            .pending_cue
            .take()
            .filter(|kind| kind.heard_with(plan.settings.mute));
        if self.refused.as_ref() == Some(&wanted) {
            return None;
        }
        let devices = Arc::clone(&self.devices);
        let AudioPlan {
            settings,
            bitrate,
            admin_mute,
            priority_right,
            duck,
            shares,
            unheard,
            channel,
        } = plan;
        let admin_mute = admin_mute.unwrap_or_default();
        let keys = self.keys.clone();
        match AudioEngine::start_on(settings, admin_mute, bitrate, devices, keys).await {
            Ok((engine, link)) => {
                if let Some(kind) = cue {
                    play_cue(&engine, kind);
                }
                if let Err(error) = engine
                    .set_priority_right(priority_right)
                    .and_then(|()| engine.set_unheard(unheard))
                    .and_then(|()| engine.set_duck(duck.clone()))
                {
                    tracing::debug!("priority speaker and closed microphone alert: {error}");
                }
                bridge.attach(link);
                self.refused = None;
                let watched = (unheard, channel);
                let mut running =
                    Running::new(engine, bitrate, admin_mute, priority_right, duck, watched);
                if let Err(error) = running.hear(shares) {
                    tracing::debug!("sounds of the shares: {error}");
                }
                self.running = Some(running);
                None
            }
            Err(error) if wanted != SYSTEM_DEFAULT => {
                // Chosen device absent: back to the system's.
                Some(AudioReport::DeviceRefused {
                    input: DeviceChoice::SystemDefault,
                    output: DeviceChoice::SystemDefault,
                    error,
                })
            }
            Err(error) => {
                self.refused = Some(wanted);
                Some(AudioReport::Failed(error))
            }
        }
    }

    async fn update(&mut self, plan: AudioPlan, bridge: &mut VoiceBridge) -> Option<AudioReport> {
        let running = self.running.as_mut()?;
        if let Err(error) = running.follow(&plan) {
            // Processing thread stopped: the chain is abandoned, it
            // will restart on the next turn.
            self.stop(bridge).await;
            return Some(AudioReport::Failed(error));
        }
        apply_devices(&mut running.engine, &plan.settings).await
    }
}

/// A lost sound (processing thread stopped) has no consequence.
fn play_cue(engine: &AudioEngine, kind: CueKind) {
    if let Err(error) = engine.play_cue(kind) {
        tracing::debug!("interface sound: {error}");
    }
}

/// Device change (F22); on failure, the old one stays.
async fn apply_devices(engine: &mut AudioEngine, wanted: &AudioSettings) -> Option<AudioReport> {
    let refused = |engine: &AudioEngine, error| {
        let settings = engine.settings();
        Some(AudioReport::DeviceRefused {
            input: settings.input.clone(),
            output: settings.output.clone(),
            error,
        })
    };
    if wanted.input != engine.settings().input
        && let Err(error) = engine.set_input_device(wanted.input.clone()).await
    {
        return refused(engine, error);
    }
    if wanted.output != engine.settings().output
        && let Err(error) = engine.set_output_device(wanted.output.clone()).await
    {
        return refused(engine, error);
    }
    None
}
