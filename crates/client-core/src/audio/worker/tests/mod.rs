//! Tests du thread de traitement, étape par étape, sur périphériques de
//! test et horloge manuelle.

mod activation;
mod cues;
#[cfg(feature = "deepfilter")]
mod noise;
#[cfg(feature = "share")]
mod share;
mod voice;

use std::sync::{Arc, mpsc as std_mpsc};

use super::*;
use crate::audio::clock::ManualClock;
use crate::audio::codec::{VoiceDecoder, VoiceEncoder};
use crate::audio::device::{CaptureSink, InputDevices, OutputDevices, PlaybackSource};
use crate::audio::fake_device::{FakeDevices, FakeStream};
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

/// Réglages où un sinus passe tel quel (la réduction de bruit est testée à
/// part : elle atténue les sons purs).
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
    /// Son du partage regardé (tests de la fonctionnalité `share`).
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    share: mpsc::Sender<IncomingFrame>,
    outgoing: mpsc::Receiver<OutgoingFrame>,
    level: watch::Receiver<Level>,
    speaking: watch::Receiver<SpeakingState>,
    mic_test: watch::Receiver<MicTestPhase>,
    #[cfg_attr(not(feature = "deepfilter"), allow(dead_code))]
    noise: watch::Receiver<NoiseStatus>,
    key: KeyState,
    /// Ce que le haut-parleur a joué (premier canal).
    played: Vec<f32>,
    /// Second canal joué, pour un haut-parleur stéréo.
    played_right: Vec<f32>,
}

/// Extrémités de test des canaux du thread.
struct Ends {
    commands: mpsc::UnboundedSender<Command>,
    incoming: mpsc::Sender<IncomingFrame>,
    share: mpsc::Sender<IncomingFrame>,
    outgoing: mpsc::Receiver<OutgoingFrame>,
    level: watch::Receiver<Level>,
    speaking: watch::Receiver<SpeakingState>,
    mic_test: watch::Receiver<MicTestPhase>,
    noise: watch::Receiver<NoiseStatus>,
    key: KeyState,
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
    let key = KeyState::new();
    let links = WorkerLinks {
        commands: commands_rx,
        incoming: incoming_rx,
        share: share_rx,
        outgoing: outgoing_tx,
        level: level_tx,
        speaking: speaking_tx,
        mic_test: mic_test_tx,
        noise: noise_tx,
        key: key.clone(),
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
        key,
    };
    (links, ends)
}

fn rig(settings: AudioSettings, rate: u32, channels: u16) -> Rig {
    let (devices, streams) = FakeDevices::new(&["a", "b"], rate, channels);
    let (links, ends) = links();
    let clock = ManualClock::default();
    let input = devices.open_input(&DeviceChoice::SystemDefault).unwrap();
    let output = devices.open_output(&DeviceChoice::SystemDefault).unwrap();
    let streams_opened = (input, output);
    let worker = Worker::new(
        &settings,
        Bitrate::DEFAULT,
        streams_opened,
        Box::new(clock.clone()),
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
        key,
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
        key,
        played: Vec::new(),
        played_right: Vec::new(),
    }
}

/// Micro et haut-parleur ouverts au démarrage.
fn opened(streams: &std_mpsc::Receiver<FakeStream>) -> (CaptureSink, PlaybackSource) {
    let Ok(FakeStream::Input { sink, .. }) = streams.try_recv() else {
        panic!("micro attendu");
    };
    let Ok(FakeStream::Output { source, .. }) = streams.try_recv() else {
        panic!("haut-parleur attendu");
    };
    (sink, source)
}

impl Rig {
    fn samples_per_tick(&self) -> usize {
        self.rate as usize / 100
    }

    /// 10 ms : le micro capte `mic` (mono), une étape, le haut-parleur
    /// consomme 10 ms.
    fn tick(&mut self, mic: &[f32]) {
        let channels = usize::from(self.channels);
        let interleaved: Vec<f32> = mic
            .iter()
            .flat_map(|&sample| std::iter::repeat_n(sample, channels))
            .collect();
        self.mic.write(&interleaved, identity);
        self.clock.advance(TICK);
        assert_eq!(self.worker.step(), Flow::Continue);
        let mut out = vec![0.0; self.samples_per_tick() * channels];
        self.speaker.fill(&mut out, identity);
        self.played.extend(out.iter().step_by(channels));
        if channels > 1 {
            self.played_right
                .extend(out.iter().skip(1).step_by(channels));
        }
    }

    /// Le micro capte un sinus pendant `ms` millisecondes.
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
