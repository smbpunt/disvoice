//! Audio engine: starts the processing thread and the devices, and
//! exposes it by messages. It does not know the transport: it returns
//! Opus frames to send and accepts those received, to be linked by the caller
//! to a [`crate::VoiceSession`].
//!
//! Enumerating and opening a device can take time: these calls go through
//! `spawn_blocking`, and the processing thread receives open streams.

use std::collections::BTreeMap;
use std::sync::Arc;

use disvoice_protocol::{Bitrate, SpeakingState, UserId};
use tokio::sync::{mpsc, oneshot, watch};

use super::clock::{Clock, SystemClock};
use super::cue::CueKind;
use super::device::{DeviceInfo, Devices, PlaybackLink};
use super::duck::Duck;
use super::gate::{AdminMute, PriorityRight, PriorityVoice};
use super::input_ring::CaptureLink;
use super::level::Level;
use super::mic_test::{MicTestAction, MicTestPhase};
use super::music::ListenVolume;
use super::settings::{
    Activation, AudioSettings, CueVolume, DeviceChoice, MicGain, MuteState, NoiseReduction, Toggle,
    UserVolume, VoiceThreshold,
};
use super::shares::HeardShares;
use super::unheard::UnheardSettings;
use super::worker::{Command, Worker, WorkerLinks};
use super::{AudioError, IncomingFrame, NoiseStatus, OutgoingFrame};
use crate::input::MicKeys;
use crate::voice::MusicFrame;
use devices::blocking;
pub(crate) use devices::{list_devices, system_devices};

/// Frames to send waiting (a little over a second).
const OUTGOING_CAPACITY: usize = 64;

/// Received frames waiting to be processed.
const INCOMING_CAPACITY: usize = 256;

/// "Transport" ends of the engine. Typically, a task sends each
/// frame of `outgoing` through [`crate::VoiceSession::send_frame`] and pushes
/// into `incoming` (through `try_send`) each frame of
/// [`crate::VoiceSession::next_frame`].
#[derive(Debug)]
pub struct VoiceLink {
    /// Opus frames of the local voice, only when one speaks.
    pub outgoing: mpsc::Receiver<OutgoingFrame>,
    /// Opus frames of the other participants.
    pub incoming: mpsc::Sender<IncomingFrame>,
    /// Stereo Opus frames of the watched shares' sounds (F122, F123), the
    /// sharer in `user_id`: played at their own volume, without echo
    /// cancellation or noise reduction.
    pub share: mpsc::Sender<IncomingFrame>,
    /// Stereo Opus frames of the music of the channel (F526), at its own volume.
    pub music: mpsc::Sender<MusicFrame>,
}

/// Audio chain running: capture, processing, playback. The settings
/// apply live.
pub struct AudioEngine {
    devices: Arc<Devices>,
    /// Dates what the microphones capture, for the processing thread.
    clock: Arc<dyn Clock>,
    commands: mpsc::UnboundedSender<Command>,
    settings: AudioSettings,
    level: watch::Receiver<Level>,
    speaking: watch::Receiver<SpeakingState>,
    mic_test: watch::Receiver<MicTestPhase>,
    noise: watch::Receiver<NoiseStatus>,
    unheard: watch::Receiver<u64>,
    priority: watch::Receiver<PriorityVoice>,
    finished: Option<oneshot::Receiver<()>>,
}

impl AudioEngine {
    /// Starts the engine on the system devices, with these
    /// settings, the voice channel bitrate (F26) and the state of the
    /// keys that open the microphone (F102, F430), written by an [`super::InputListener`].
    pub async fn start(
        settings: AudioSettings,
        bitrate: Bitrate,
        keys: MicKeys,
    ) -> Result<(Self, VoiceLink), AudioError> {
        let devices = Arc::new(system_devices());
        Self::start_on(settings, AdminMute::Free, bitrate, devices, keys).await
    }

    /// Starts the engine on given devices, with the system
    /// clock; `admin`: microphone already cut by an admin (F108).
    pub(crate) async fn start_on(
        settings: AudioSettings,
        admin: AdminMute,
        bitrate: Bitrate,
        devices: Arc<Devices>,
        keys: MicKeys,
    ) -> Result<(Self, VoiceLink), AudioError> {
        let clock = Arc::new(SystemClock::new());
        Self::start_with(settings, admin, bitrate, devices, clock, keys).await
    }

    /// Starts the engine on given devices and clock.
    pub(crate) async fn start_with(
        settings: AudioSettings,
        admin: AdminMute,
        bitrate: Bitrate,
        devices: Arc<Devices>,
        clock: Arc<dyn Clock>,
        keys: MicKeys,
    ) -> Result<(Self, VoiceLink), AudioError> {
        let (input, output) = (settings.input.clone(), settings.output.clone());
        let dated_by = Arc::clone(&clock);
        let streams = blocking(&devices, move |devices| {
            let input = devices.inputs.open_input(&input, dated_by)?;
            Ok((input, devices.outputs.open_output(&output)?))
        })
        .await?;
        let (commands, commands_rx) = mpsc::unbounded_channel();
        let (outgoing_tx, outgoing) = mpsc::channel(OUTGOING_CAPACITY);
        let (incoming, incoming_rx) = mpsc::channel(INCOMING_CAPACITY);
        let (share, share_rx) = mpsc::channel(INCOMING_CAPACITY);
        let (music, music_rx) = mpsc::channel(INCOMING_CAPACITY);
        let (level_tx, level) = watch::channel(Level::SILENCE);
        let (speaking_tx, speaking) = watch::channel(SpeakingState::Silent);
        let (mic_test_tx, mic_test) = watch::channel(MicTestPhase::Idle);
        let (noise_tx, noise) = watch::channel(NoiseStatus::AsChosen);
        let (unheard_tx, unheard) = watch::channel(0);
        let (priority_tx, priority) = watch::channel(PriorityVoice::Off);
        let links = WorkerLinks {
            commands: commands_rx,
            incoming: incoming_rx,
            share: share_rx,
            music: music_rx,
            outgoing: outgoing_tx,
            level: level_tx,
            speaking: speaking_tx,
            mic_test: mic_test_tx,
            noise: noise_tx,
            unheard: unheard_tx,
            priority: priority_tx,
            keys,
        };
        let worker = Worker::new(
            &settings,
            admin,
            bitrate,
            streams,
            Arc::clone(&clock),
            links,
        )?;
        let finished = spawn_worker(worker)?;
        let engine = Self {
            devices,
            clock,
            commands,
            settings,
            level,
            speaking,
            mic_test,
            noise,
            unheard,
            priority,
            finished: Some(finished),
        };
        let link = VoiceLink {
            outgoing,
            incoming,
            share,
            music,
        };
        Ok((engine, link))
    }

    /// Settings in force, to persist.
    pub fn settings(&self) -> &AudioSettings {
        &self.settings
    }

    /// Microphone gain (F23).
    pub fn set_gain(&mut self, gain: MicGain) -> Result<(), AudioError> {
        self.command(Command::Gain(gain))?;
        self.settings.gain = gain;
        Ok(())
    }

    /// Voice activation threshold (F20).
    pub fn set_threshold(&mut self, threshold: VoiceThreshold) -> Result<(), AudioError> {
        self.command(Command::Threshold(threshold))?;
        self.settings.threshold = threshold;
        Ok(())
    }

    /// Starts or stops the microphone test (F127); nothing is sent
    /// during the test.
    pub(crate) fn drive_mic_test(&self, action: MicTestAction) -> Result<(), AudioError> {
        self.command(Command::MicTest(action))
    }

    /// Noise reduction (F126).
    pub fn set_noise_reduction(&mut self, level: NoiseReduction) -> Result<(), AudioError> {
        self.command(Command::NoiseReduction(level))?;
        self.settings.noise_reduction = level;
        Ok(())
    }

    /// Applies the level again: an unavailable "Advanced" is retried (F126).
    pub(crate) fn retry_noise_reduction(&self) -> Result<(), AudioError> {
        self.command(Command::NoiseReduction(self.settings.noise_reduction))
    }

    /// Voice activation or push-to-talk (F99).
    pub fn set_activation(&mut self, activation: Activation) -> Result<(), AudioError> {
        self.command(Command::Activation(activation))?;
        self.settings.activation = activation;
        Ok(())
    }

    /// Microphone cut by an admin (F102, F108): it takes precedence over the
    /// push-to-talk key and voice activation.
    pub(crate) fn set_admin_mute(&self, admin: AdminMute) -> Result<(), AudioError> {
        self.command(Command::AdminMute(admin))
    }

    /// May the priority speaker key open the microphone (F431)? Denied before
    /// the first call.
    pub(crate) fn set_priority_right(&self, right: PriorityRight) -> Result<(), AudioError> {
        self.command(Command::PriorityRight(right))
    }

    /// Whom a priority speaker lowers (F433); nobody before the first call.
    pub(crate) fn set_duck(&self, duck: Duck) -> Result<(), AudioError> {
        self.command(Command::Duck(duck))
    }

    /// When to watch for a voice that nobody hears (F442, F446); nothing is
    /// before the first call.
    pub(crate) fn set_unheard(&self, settings: UnheardSettings) -> Result<(), AudioError> {
        self.command(Command::Unheard(settings))
    }

    /// Another voice channel without a stop of the engine: a microphone still
    /// closed there is a new cut (F444), and the voices start afresh (F433).
    pub(crate) fn channel_changed(&self) -> Result<(), AudioError> {
        self.command(Command::ChannelChanged)
    }

    /// Echo cancellation (F23).
    pub fn set_echo_cancellation(&mut self, toggle: Toggle) -> Result<(), AudioError> {
        self.command(Command::EchoCancellation(toggle))?;
        self.settings.echo_cancellation = toggle;
        Ok(())
    }

    /// Microphone and headset (F21).
    pub fn set_mute(&mut self, mute: MuteState) -> Result<(), AudioError> {
        self.command(Command::Mute(mute))?;
        self.settings.mute = mute;
        Ok(())
    }

    /// Local volume of another user (F24).
    pub fn set_user_volume(&mut self, user: UserId, volume: UserVolume) -> Result<(), AudioError> {
        self.command(Command::UserVolume(user, volume))?;
        self.settings.user_volumes.insert(user, volume);
        Ok(())
    }

    /// Shares heard, each at its own volume (F123, F463); none before the
    /// first call. "Headset muted" mutes them too.
    pub(crate) fn set_shares(&self, heard: HeardShares) -> Result<(), AudioError> {
        self.command(Command::Shares(heard))
    }

    /// My own volume of the music (F526); 50% before the first call.
    pub(crate) fn set_music_volume(&self, volume: ListenVolume) -> Result<(), AudioError> {
        self.command(Command::MusicVolume(volume))
    }

    /// Replaces all the per-user volumes (F24), for example when
    /// switching to another server's voice, where the identifiers differ.
    pub fn set_user_volumes(
        &mut self,
        volumes: BTreeMap<UserId, UserVolume>,
    ) -> Result<(), AudioError> {
        self.command(Command::Volumes(volumes.clone()))?;
        self.settings.user_volumes = volumes;
        Ok(())
    }

    /// Encoding bitrate, that of the voice channel (F26).
    pub fn set_bitrate(&self, bitrate: Bitrate) -> Result<(), AudioError> {
        self.command(Command::Bitrate(bitrate))
    }

    /// Plays an interface sound, locally (F58, F59). Whether it must be
    /// played is decided before, by the application model (F60, F358).
    pub fn play_cue(&self, kind: CueKind) -> Result<(), AudioError> {
        self.command(Command::Cue(kind))
    }

    /// Volume of the interface sounds (F60).
    pub fn set_cue_volume(&mut self, volume: CueVolume) -> Result<(), AudioError> {
        self.command(Command::CueVolume(volume))?;
        self.settings.cue_volume = volume;
        Ok(())
    }

    /// Available input devices (F22).
    pub async fn input_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        blocking(&self.devices, |devices| devices.inputs.inputs()).await
    }

    /// Available output devices (F22).
    pub async fn output_devices(&self) -> Result<Vec<DeviceInfo>, AudioError> {
        blocking(&self.devices, |devices| devices.outputs.outputs()).await
    }

    /// Changes microphone live (F22); on failure, the old one stays active.
    pub async fn set_input_device(&mut self, choice: DeviceChoice) -> Result<(), AudioError> {
        let (device, clock) = (choice.clone(), Arc::clone(&self.clock));
        let link: CaptureLink = blocking(&self.devices, move |devices| {
            devices.inputs.open_input(&device, clock)
        })
        .await?;
        self.command(Command::Input(link))?;
        self.settings.input = choice;
        Ok(())
    }

    /// Changes speaker live (F22); on failure, the old one stays
    /// active.
    pub async fn set_output_device(&mut self, choice: DeviceChoice) -> Result<(), AudioError> {
        let device = choice.clone();
        let link: PlaybackLink = blocking(&self.devices, move |devices| {
            devices.outputs.open_output(&device)
        })
        .await?;
        self.command(Command::Output(link))?;
        self.settings.output = choice;
        Ok(())
    }

    /// Stops the engine and waits for the devices to close.
    pub async fn stop(self) {
        self.stop_with(Command::Stop).await;
    }

    /// Stops the engine once the interface sound in progress has played in
    /// full (F58), capturing nothing more; waits for the devices to close.
    pub async fn finish(self) {
        self.stop_with(Command::Finish).await;
    }

    async fn stop_with(mut self, command: Command) {
        let _ = self.commands.send(command);
        if let Some(finished) = self.finished.take() {
            let _ = finished.await;
        }
    }

    fn command(&self, command: Command) -> Result<(), AudioError> {
        self.commands.send(command).map_err(|_| AudioError::Stopped)
    }
}

/// Starts the engine thread; the returned receiver closes when it stops.
fn spawn_worker(worker: Worker) -> Result<oneshot::Receiver<()>, AudioError> {
    let (finished_tx, finished) = oneshot::channel::<()>();
    std::thread::Builder::new()
        .name("disvoice-audio".into())
        .spawn(move || {
            let _finished = finished_tx;
            worker.run();
        })
        .map_err(AudioError::device)?;
    Ok(finished)
}

impl std::fmt::Debug for AudioEngine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AudioEngine")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        // Without waiting: the thread stops by itself at the next step.
        let _ = self.commands.send(Command::Stop);
    }
}

mod devices;
mod readings;
#[cfg(test)]
mod tests;
