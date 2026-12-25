//! Tests of the processing thread, step by step, on test devices
//! and manual clock.

mod activation;
mod closed;
mod cues;
mod duck;
mod heard;
#[cfg(feature = "share")]
mod load;
#[cfg(feature = "deepfilter")]
mod noise;
mod priority;
mod reopening;
mod rest;
mod scene;
#[cfg(feature = "share")]
mod share;
mod unheard;
mod voice;

use std::collections::BTreeMap;
use std::sync::mpsc as std_mpsc;

use disvoice_protocol::UserId;

use super::*;
use crate::audio::call_length::CallLength;
use crate::audio::clock::ManualClock;
use crate::audio::codec::{VoiceDecoder, VoiceEncoder};
use crate::audio::cue::CueKind;
use crate::audio::device::{InputDevices, OutputDevices, PlaybackSource};
use crate::audio::fake_device::{FakeDevices, FakeStream};
use crate::audio::gate::PriorityRight;
use crate::audio::input_ring::CaptureSink;
use crate::audio::level::LevelDisplay;
use crate::audio::mic_test::MicTestAction;
use crate::audio::settings::{
    Activation, MicGain, NoiseReduction, Toggle, UserVolume, VoiceThreshold,
};
use crate::audio::shares::HeardShares;
use crate::audio::test_signals::{rising_zero_crossings, rms, sine_at, white_noise};
use crate::audio::{CueVolume, DeviceChoice, FRAME_SAMPLES, MuteState, SAMPLE_RATE};
use crate::input::{
    FakeInput, InputBinding, InputEvent, InputListener, InputSink, MouseButton, WatchList,
};

const TICK: Duration = Duration::from_millis(10);

fn identity(sample: f32) -> f32 {
    sample
}

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Settings where a sine passes as is (noise reduction is tested
/// separately: it attenuates pure tones).
fn plain_settings() -> AudioSettings {
    AudioSettings {
        noise_reduction: NoiseReduction::Off,
        echo_cancellation: Toggle::Off,
        ..AudioSettings::default()
    }
}

struct Rig {
    worker: Worker,
    clock: ManualClock,
    devices: FakeDevices,
    streams: std_mpsc::Receiver<FakeStream>,
    mic: CaptureSink,
    speaker: PlaybackSource,
    rate: u32,
    channels: u16,
    commands: mpsc::UnboundedSender<Command>,
    incoming: mpsc::Sender<IncomingFrame>,
    /// Watched share's sound (`share` feature tests).
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    share: mpsc::Sender<IncomingFrame>,
    outgoing: mpsc::Receiver<OutgoingFrame>,
    level: watch::Receiver<Level>,
    speaking: watch::Receiver<SpeakingState>,
    mic_test: watch::Receiver<MicTestPhase>,
    #[cfg_attr(not(feature = "deepfilter"), allow(dead_code))]
    noise: watch::Receiver<NoiseStatus>,
    unheard: watch::Receiver<u64>,
    priority: watch::Receiver<PriorityVoice>,
    keys: MicKeys,
    /// What the speaker played (first channel).
    played: Vec<f32>,
    /// Second channel played, for a stereo speaker.
    played_right: Vec<f32>,
}

/// Test ends of the thread's channels.
struct Ends {
    commands: mpsc::UnboundedSender<Command>,
    incoming: mpsc::Sender<IncomingFrame>,
    share: mpsc::Sender<IncomingFrame>,
    outgoing: mpsc::Receiver<OutgoingFrame>,
    level: watch::Receiver<Level>,
    speaking: watch::Receiver<SpeakingState>,
    mic_test: watch::Receiver<MicTestPhase>,
    noise: watch::Receiver<NoiseStatus>,
    unheard: watch::Receiver<u64>,
    priority: watch::Receiver<PriorityVoice>,
    keys: MicKeys,
}

fn links() -> (WorkerLinks, Ends) {
    let (commands, commands_rx) = mpsc::unbounded_channel();
    let (outgoing_tx, outgoing) = mpsc::channel(1_000);
    let (incoming, incoming_rx) = mpsc::channel(1_000);
    let (share, share_rx) = mpsc::channel(1_000);
    let (level_tx, level) = watch::channel(Level::SILENCE);
    let (speaking_tx, speaking) = watch::channel(SpeakingState::Silent);
    let (mic_test_tx, mic_test) = watch::channel(MicTestPhase::Idle);
    let (noise_tx, noise) = watch::channel(NoiseStatus::AsChosen);
    let (unheard_tx, unheard) = watch::channel(0);
    let keys = MicKeys::new();
    let (priority_tx, priority) = watch::channel(PriorityVoice::Off);
    let links = WorkerLinks {
        commands: commands_rx,
        incoming: incoming_rx,
        share: share_rx,
        outgoing: outgoing_tx,
        level: level_tx,
        speaking: speaking_tx,
        mic_test: mic_test_tx,
        noise: noise_tx,
        unheard: unheard_tx,
        priority: priority_tx,
        keys: keys.clone(),
    };
    let ends = Ends {
        commands,
        incoming,
        share,
        outgoing,
        level,
        speaking,
        mic_test,
        noise,
        unheard,
        priority,
        keys,
    };
    (links, ends)
}

fn rig(settings: AudioSettings, rate: u32, channels: u16) -> Rig {
    rig_muted(settings, AdminMute::Free, rate, channels)
}

/// Like [`rig`], the microphone being cut or not by an admin from the start.
fn rig_muted(settings: AudioSettings, admin: AdminMute, rate: u32, channels: u16) -> Rig {
    let (devices, streams) = FakeDevices::new(&["a", "b"], rate, channels);
    let (links, ends) = links();
    let clock = ManualClock::default();
    let dated_by = Arc::new(clock.clone());
    let input = devices
        .open_input(&DeviceChoice::SystemDefault, dated_by, CallLength::System)
        .unwrap();
    let output = devices
        .open_output(&DeviceChoice::SystemDefault, CallLength::System)
        .unwrap();
    let streams_opened = (input, output);
    let worker = Worker::new(
        &settings,
        admin,
        Bitrate::DEFAULT,
        streams_opened,
        Arc::new(clock.clone()),
        links,
    )
    .unwrap();
    let (mic, speaker) = opened(&streams);
    let Ends {
        commands,
        incoming,
        share,
        outgoing,
        level,
        speaking,
        mic_test,
        noise,
        unheard,
        priority,
        keys,
    } = ends;
    Rig {
        worker,
        clock,
        devices,
        streams,
        mic,
        speaker,
        rate,
        channels,
        commands,
        incoming,
        share,
        outgoing,
        level,
        speaking,
        mic_test,
        noise,
        unheard,
        priority,
        keys,
        played: Vec::new(),
        played_right: Vec::new(),
    }
}

/// Microphone and speaker open at startup.
fn opened(streams: &std_mpsc::Receiver<FakeStream>) -> (CaptureSink, PlaybackSource) {
    let Ok(FakeStream::Input { sink, .. }) = streams.try_recv() else {
        panic!("microphone expected");
    };
    let Ok(FakeStream::Output { source, .. }) = streams.try_recv() else {
        panic!("speaker expected");
    };
    (sink, source)
}

impl Rig {
    /// Sends a command, applied at once.
    fn order(&mut self, command: Command) {
        self.commands.send(command).unwrap();
        assert_eq!(self.worker.step(), Flow::Continue);
    }

    fn samples_per_tick(&self) -> usize {
        self.rate as usize / 100
    }

    /// 10 ms: one step for the changes made just before, the microphone
    /// picks up `mic` (mono), one step, the speaker consumes 10 ms.
    fn tick(&mut self, mic: &[f32]) {
        let channels = usize::from(self.channels);
        let interleaved: Vec<f32> = mic
            .iter()
            .flat_map(|&sample| std::iter::repeat_n(sample, channels))
            .collect();
        assert_eq!(self.worker.step(), Flow::Continue);
        self.clock.advance(TICK);
        self.mic.write(&interleaved, identity);
        assert_eq!(self.worker.step(), Flow::Continue);
        let mut out = vec![0.0; self.samples_per_tick() * channels];
        self.speaker.fill(&mut out, identity);
        self.played.extend(out.iter().step_by(channels));
        if channels > 1 {
            self.played_right
                .extend(out.iter().skip(1).step_by(channels));
        }
    }

    /// The microphone captures a sine for `ms` millisecondes.
    fn speak(&mut self, frequency: f32, amplitude: f32, ms: usize) {
        let signal = sine_at(
            frequency,
            amplitude,
            self.rate as usize * ms / 1000,
            self.rate,
        );
        for chunk in signal.chunks(self.samples_per_tick()) {
            self.tick(chunk);
        }
    }

    fn sent(&mut self) -> Vec<OutgoingFrame> {
        std::iter::from_fn(|| self.outgoing.try_recv().ok()).collect()
    }
}
