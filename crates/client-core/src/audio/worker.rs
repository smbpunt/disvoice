//! Processing thread: links the devices' ring buffers
//! to the transmit and receive chains, applies the settings received by
//! messages and publishes microphone level and speech state. It is not real
//! time: it may allocate (Opus frames) and runs in small steps. It
//! opens no device (slow call): it receives already-open streams.
//!
//! The interface sounds (F58) and the microphone test playback (F127) are
//! added here to the mix, before it serves as the reference for echo
//! cancellation, and not in the speaker callback: the latter only reads
//! the ring buffer.
//!
//! The push-to-talk (F102) and priority speaker (F430) keys and the announced
//! cuts of the microphone (F447) are read at each step in atomics
//! ([`MicKeys`]), written outside the application engine, lock-free: a cut
//! never waits for it.
//!
//! The opening of the microphone is dated here, once every change of state
//! is known and before the blocks are processed: what was captured before
//! that instant is thrown away by the transmit chain.
//!
//! The sounds of the watched shares (F123, F463) and the music of the channel
//! (F526) are added after the voice, in stereo. They never go through echo cancellation or noise reduction:
//! the played frame, downmixed to mono, serves only as a reference for
//! echo cancellation, so that a viewer's microphone on speakers
//! does not send this sound back into voice.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{Bitrate, SpeakingState, UserId};
use tokio::sync::{mpsc, watch};

use super::capture::{BlockOutput, CapturePipeline};
use super::clock::Clock;
use super::cue::{CueKind, CuePlayer};
use super::device::PlaybackLink;
use super::duck::Duck;
use super::gate::{AdminMute, AnnouncedCut, PriorityRight, PriorityVoice, RELEASE_BLOCKS};
use super::input_ring::CaptureLink;
use super::level::Level;
use super::mic_test::{MicTestAction, MicTestPhase};
use super::music::ListenVolume;
use super::playback::PlaybackPipeline;
use super::settings::{
    Activation, AudioSettings, CueVolume, MicGain, MuteState, NoiseReduction, Toggle, UserVolume,
    VoiceThreshold,
};
use super::shares::HeardShares;
use super::unheard::UnheardSettings;
use super::{AudioError, BLOCK_SAMPLES, FRAME_SAMPLES, IncomingFrame, NoiseStatus, OutgoingFrame};
use crate::input::MicKeys;
use crate::voice::MusicFrame;
use paths::{InputPath, OutputPath};

/// Pause between two steps.
const POLL: Duration = Duration::from_millis(2);

/// Maximum wait for a sound to end before stopping: a speaker that
/// no longer reads its buffer does not hold the thread.
const FINISH_LIMIT: Duration = Duration::from_secs(1);

/// Hold of the keys after their release, in time: counted in blocks, it would
/// never end with a microphone that delivers nothing.
const RELEASE_HOLD: Duration = Duration::from_millis(10 * RELEASE_BLOCKS as u64);

/// Engine order to the processing thread.
pub(crate) enum Command {
    Gain(MicGain),
    Threshold(VoiceThreshold),
    NoiseReduction(NoiseReduction),
    EchoCancellation(Toggle),
    Mute(MuteState),
    /// Voice activation or push-to-talk (F99).
    Activation(Activation),
    /// Microphone cut by an admin (F102).
    AdminMute(AdminMute),
    /// May the priority speaker key open the microphone (F431)?
    PriorityRight(PriorityRight),
    /// When to watch for a voice that nobody hears (F442, F446).
    Unheard(UnheardSettings),
    /// Another voice channel, the chain keeps running (F433, F444).
    ChannelChanged,
    /// Microphone test (F127).
    MicTest(MicTestAction),
    UserVolume(UserId, UserVolume),
    /// Whom a priority speaker lowers (F433).
    Duck(Duck),
    /// Shares heard, each at its own volume (F463).
    Shares(HeardShares),
    /// My own volume of the music (F526).
    MusicVolume(ListenVolume),
    /// All the volumes, replaced at once.
    Volumes(BTreeMap<UserId, UserVolume>),
    Bitrate(Bitrate),
    /// New microphone, already open: the old one is closed.
    Input(CaptureLink),
    /// New speaker, already open: the old one is closed.
    Output(PlaybackLink),
    /// Interface sound to play locally (F58).
    Cue(CueKind),
    /// Volume of the interface sounds (F60).
    CueVolume(CueVolume),
    /// Stop as soon as the current sound has played: nothing is captured or
    /// sent any more, no voice is played any more.
    Finish,
    /// Immediate stop.
    Stop,
}

/// Outcome of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Continue,
    Stop,
}

/// Channels to the engine and the transport.
pub(crate) struct WorkerLinks {
    pub(crate) commands: mpsc::UnboundedReceiver<Command>,
    pub(crate) incoming: mpsc::Receiver<IncomingFrame>,
    /// Sounds of the watched shares, the sharer in `user_id`.
    pub(crate) share: mpsc::Receiver<IncomingFrame>,
    /// Music of the channel.
    pub(crate) music: mpsc::Receiver<MusicFrame>,
    pub(crate) outgoing: mpsc::Sender<OutgoingFrame>,
    pub(crate) level: watch::Sender<Level>,
    pub(crate) speaking: watch::Sender<SpeakingState>,
    /// Microphone test step (F127).
    pub(crate) mic_test: watch::Sender<MicTestPhase>,
    /// State of the noise reduction (F126).
    pub(crate) noise: watch::Sender<NoiseStatus>,
    /// Alerts "nobody hears you" given so far (F443), for the interface
    /// alone: nothing sent to a server may depend on it (F447).
    pub(crate) unheard: watch::Sender<u64>,
    /// Does my voice go out with priority (F430)?
    pub(crate) priority: watch::Sender<PriorityVoice>,
    /// Keys that open the microphone, written by the system listener.
    pub(crate) keys: MicKeys,
}

/// State of the processing thread.
pub(crate) struct Worker {
    capture: CapturePipeline,
    playback: PlaybackPipeline,
    input: InputPath,
    output: OutputPath,
    /// The one that dates what the microphone captures.
    clock: Arc<dyn Clock>,
    links: WorkerLinks,
    /// When the microphone last delivered a block.
    last_block: Duration,
    /// Stop requested after the current sound, at the latest at this instant.
    finish_by: Option<Duration>,
}

impl Worker {
    /// Prepares the chains on already-open devices; the waveforms
    /// of the interface sounds are computed here, once. The microphone is
    /// closed from the start if `settings` or `admin` say so (F447).
    pub(crate) fn new(
        settings: &AudioSettings,
        admin: AdminMute,
        bitrate: Bitrate,
        (input, output): (CaptureLink, PlaybackLink),
        clock: Arc<dyn Clock>,
        links: WorkerLinks,
    ) -> Result<Self, AudioError> {
        let cues = CuePlayer::new(settings.cue_volume);
        let playback = PlaybackPipeline::new(settings.user_volumes.clone(), settings.mute, cues);
        Ok(Self {
            capture: CapturePipeline::new(settings, admin, bitrate)?,
            playback,
            input: InputPath::new(input),
            output: OutputPath::new(output),
            last_block: clock.now(),
            clock,
            links,
            finish_by: None,
        })
    }

    /// Loops until the engine stops.
    pub(crate) fn run(mut self) {
        while self.step() == Flow::Continue {
            std::thread::sleep(POLL);
        }
    }

    /// One step: commands, received frames, playback, then capture (the
    /// echo reference precedes the microphone that hears it).
    pub(crate) fn step(&mut self) -> Flow {
        // Read before the commands: no cut announced any more means that the
        // order it led to is already in the queue.
        let cuts = self.links.keys.cuts();
        let announced = AnnouncedCut::of(cuts.pending());
        let priority_loss = AnnouncedCut::of(cuts.priority_loss_pending());
        if self.handle_commands() == Flow::Stop {
            return Flow::Stop;
        }
        let speaking = self.capture.set_announced_cut(announced);
        self.announce(speaking);
        self.capture.set_priority_loss(priority_loss);
        let now = self.clock.now();
        if let Some(deadline) = self.finish_by {
            return self.finish_step(now, deadline);
        }
        while let Ok(frame) = self.links.incoming.try_recv() {
            if let Err(error) = self.playback.push(frame, now) {
                tracing::warn!("voice reception: {error}");
            }
        }
        while let Ok(frame) = self.links.share.try_recv() {
            if let Err(error) = self.playback.push_share(frame, now) {
                tracing::warn!("share sound reception: {error}");
            }
        }
        while let Ok(frame) = self.links.music.try_recv() {
            if let Err(error) = self.playback.push_music(frame, now) {
                tracing::warn!("music reception: {error}");
            }
        }
        self.play(now);
        self.capture(now);
        self.publish_states();
        Flow::Continue
    }

    /// State of the chain after a step, told when it changes.
    fn publish_states(&self) {
        fn tell<T: PartialEq>(sender: &watch::Sender<T>, state: T) {
            sender.send_if_modified(|current| {
                let changed = *current != state;
                *current = state;
                changed
            });
        }
        tell(&self.links.mic_test, self.capture.mic_test_phase());
        tell(&self.links.noise, self.capture.noise_status());
        tell(&self.links.priority, self.capture.priority_voice());
    }

    fn handle_commands(&mut self) -> Flow {
        loop {
            match self.links.commands.try_recv() {
                Ok(Command::Stop) | Err(mpsc::error::TryRecvError::Disconnected) => {
                    return Flow::Stop;
                }
                Ok(command) => self.apply(command),
                Err(mpsc::error::TryRecvError::Empty) => return Flow::Continue,
            }
        }
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Gain(gain) => self.capture.set_gain(gain),
            Command::Threshold(threshold) => self.capture.set_threshold(threshold),
            Command::NoiseReduction(level) => self.capture.set_noise_reduction(level),
            Command::EchoCancellation(toggle) => self.capture.set_echo_cancellation(toggle),
            Command::Mute(mute) => {
                self.playback.set_mute(mute);
                let speaking = self.capture.set_mute(mute);
                self.announce(speaking);
            }
            Command::Activation(activation) => self.capture.set_activation(activation),
            Command::AdminMute(admin) => {
                let speaking = self.capture.set_admin_mute(admin);
                self.announce(speaking);
            }
            Command::PriorityRight(right) => self.capture.set_priority_right(right),
            Command::Unheard(settings) => self.capture.set_unheard(settings),
            Command::ChannelChanged => self.change_channel(),
            Command::MicTest(action) => {
                let speaking = self.capture.mic_test(action);
                self.announce(speaking);
            }
            Command::UserVolume(user, volume) => self.playback.set_volume(user, volume),
            Command::Duck(duck) => self.playback.set_duck(duck),
            Command::Shares(heard) => self.playback.hear_shares(&heard, self.clock.now()),
            Command::MusicVolume(volume) => self.playback.set_music_volume(volume),
            Command::Volumes(volumes) => self.playback.set_volumes(volumes),
            Command::Bitrate(bitrate) => {
                if let Err(error) = self.capture.set_bitrate(bitrate) {
                    tracing::warn!("encoder bitrate: {error}");
                }
            }
            Command::Input(link) => {
                self.input = InputPath::new(link);
                self.capture.restart();
            }
            Command::Output(link) => self.output = OutputPath::new(link),
            Command::Cue(kind) => self.playback.play_cue(kind),
            Command::CueVolume(volume) => self.playback.set_cue_volume(volume),
            Command::Finish => {
                self.playback.forget_voices();
                self.finish_by = Some(self.clock.now() + FINISH_LIMIT);
            }
            Command::Stop => {}
        }
    }

    fn change_channel(&mut self) {
        self.capture.change_channel();
        // The voices of the new place start at their own level, not at the one
        // reached in the old place, maybe by someone else.
        self.playback.forget_voices();
        // Nor is the end of its music mixed with the one played here.
        while self.links.music.try_recv().is_ok() {}
    }

    fn announce(&self, speaking: Option<SpeakingState>) {
        if let Some(state) = speaking {
            self.links.speaking.send_replace(state);
        }
    }

    /// Stop step: the current sound is written to the end, then the
    /// thread waits for the speaker to have read it. Neither capture nor voice
    /// received: nothing goes out after leaving the channel.
    fn finish_step(&mut self, now: Duration, deadline: Duration) -> Flow {
        while self.links.incoming.try_recv().is_ok() {}
        while self.links.share.try_recv().is_ok() {}
        while self.links.music.try_recv().is_ok() {}
        if self.playback.cue_playing() {
            self.play(now);
        }
        let played = !self.playback.cue_playing() && self.output.link.queued() == 0;
        if played || now >= deadline {
            Flow::Stop
        } else {
            Flow::Continue
        }
    }

    /// Keeps the speaker fed; each played frame, microphone test
    /// playback, share sound and music included, also serves as the reference for
    /// echo cancellation (downmixed to mono).
    fn play(&mut self, now: Duration) {
        while self.output.needs_more() {
            let mut mix = *self.playback.voices(now);
            self.capture.replay_into(&mut mix);
            let stereo = *self.playback.render(&mix, now);
            let mut reference = [0.0; FRAME_SAMPLES];
            for (sample, pair) in reference.iter_mut().zip(stereo.as_chunks::<2>().0) {
                *sample = (pair[0] + pair[1]) * 0.5;
            }
            for half in reference.as_chunks::<BLOCK_SAMPLES>().0 {
                self.capture.render(half);
            }
            self.output.write(&stereo);
        }
    }

    fn capture(&mut self, now: Duration) {
        let keys = &self.links.keys;
        self.capture.set_push_to_talk(keys.push_to_talk.position());
        self.capture
            .set_priority_speaker(keys.priority_speaker.position());
        if self.capture.take_opening().is_some() {
            // Before reading: what the callback writes from now on carries
            // its own capture instant.
            self.input.opened(self.clock.now());
        }
        self.input.read();
        while let Some(block) = self.input.next_block() {
            self.last_block = now;
            let output = self.capture.process(block);
            self.publish(output);
        }
        if now.saturating_sub(self.last_block) >= RELEASE_HOLD {
            self.capture.end_holds();
        }
    }

    fn publish(&mut self, output: BlockOutput) {
        self.links.level.send_replace(output.level);
        if let Some(state) = output.speaking {
            self.links.speaking.send_replace(state);
        }
        if output.unheard.is_some() {
            self.links.unheard.send_modify(|alerts| *alerts += 1);
        }
        if let Some(frame) = output.frame
            && let Err(mpsc::error::TrySendError::Full(_)) = self.links.outgoing.try_send(frame)
        {
            tracing::debug!("send queue full: frame lost");
        }
    }
}

mod paths;
#[cfg(test)]
mod tests;
