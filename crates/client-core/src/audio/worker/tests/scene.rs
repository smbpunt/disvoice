//! A take of the reopening tests (F447): a sound A captured until the
//! microphone opens, one way or another, then a sound B; what is sent from
//! the opening on is decoded ([`Heard`]) to be compared with both.

use super::heard::Heard;
use super::*;
use crate::audio::denoise::NoiseStage;
use crate::audio::denoise::fakes::Delayed;
use crate::audio::test_signals::vowel;

/// Samples per millisecond at 48 kHz.
pub(super) const MS: usize = 48;

/// Time the device takes to deliver what it captured, beyond its period.
const DEVICE_DELAY_MS: usize = 15;

/// A before the opening: enough for the reducers to take it for a voice.
const BEFORE_MS: usize = 500;

/// What the microphone's buffer already holds when it is first read.
const BUFFERED_MS: usize = 150;

/// B after the opening.
const AFTER_MS: usize = 250;

/// Delay of the fake reducer, in blocks.
pub(super) const FAKE_BLOCKS: usize = 3;

/// How the microphone opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    MicButton,
    HeadsetRestored,
    /// The same, the chain having stopped processing meanwhile.
    HeadsetRestoredAfterRest,
    AdminMuteLifted,
    PushToTalkKey,
    /// Priority speaker key, push-to-talk not pressed (F430).
    PriorityKey,
    ChainStart,
    NewMicrophone,
    /// Cut and lifting received in the same step.
    CutAndRestoredAtOnce,
    /// Cut announced and settled between two steps, without a change.
    AnnouncedCutEnded,
}

impl Way {
    pub(super) const ALL: [Self; 10] = [
        Self::MicButton,
        Self::HeadsetRestored,
        Self::HeadsetRestoredAfterRest,
        Self::AdminMuteLifted,
        Self::PushToTalkKey,
        Self::PriorityKey,
        Self::ChainStart,
        Self::NewMicrophone,
        Self::CutAndRestoredAtOnce,
        Self::AnnouncedCutEnded,
    ];

    /// Time the microphone stays closed, A playing.
    fn closed_ms(self) -> usize {
        match self {
            // Beyond the silence played before the rest.
            Self::HeadsetRestoredAfterRest => 2 * BEFORE_MS,
            Self::MicButton
            | Self::HeadsetRestored
            | Self::AdminMuteLifted
            | Self::PushToTalkKey
            | Self::PriorityKey
            | Self::ChainStart
            | Self::NewMicrophone
            | Self::CutAndRestoredAtOnce
            | Self::AnnouncedCutEnded => BEFORE_MS,
        }
    }
}

/// What the microphone captures before the opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Before {
    Silence,
    A,
    /// A with its polarity inverted: same energy, thus the same reaction of
    /// the noise reducers; what differs from A in the end is A itself.
    InvertedA,
}

/// Noise reducers of the chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reducers {
    Real,
    /// "Standard" replaced by a pure delay of [`FAKE_BLOCKS`], which hands
    /// back everything it heard.
    Delaying,
}

/// What is played, and through what.
#[derive(Debug, Clone, Copy)]
pub(super) struct Scene {
    pub(super) level: NoiseReduction,
    pub(super) reducers: Reducers,
    /// Levels chosen one after the other from 10 ms after the opening on.
    pub(super) then: &'static [NoiseReduction],
    pub(super) way: Way,
    /// `false`: witness, the chain keeps what it should throw away.
    pub(super) rejection: bool,
    pub(super) before: Before,
    /// Is B played after it?
    pub(super) b: bool,
}

/// Microphone whose sound depends on the instant it is captured.
struct Take {
    rig: Rig,
    scene: Scene,
    a: Vec<f32>,
    b: Vec<f32>,
    /// Instant, in samples since the start.
    now: usize,
    /// Opening of the microphone, in samples.
    opened: Option<usize>,
    /// Samples delivered to the chain, and those before the opening.
    delivered: usize,
    edge: usize,
}

impl Take {
    fn new(scene: Scene) -> Self {
        let mut settings = AudioSettings {
            activation: Activation::PushToTalk,
            noise_reduction: NoiseReduction::Off,
            echo_cancellation: Toggle::On,
            ..AudioSettings::default()
        };
        let mut admin = AdminMute::Free;
        match scene.way {
            Way::MicButton => settings.mute = MuteState::MicMuted,
            Way::HeadsetRestored | Way::HeadsetRestoredAfterRest => {
                settings.mute = MuteState::Deafened;
            }
            Way::AdminMuteLifted => admin = AdminMute::Muted,
            Way::PushToTalkKey
            | Way::PriorityKey
            | Way::ChainStart
            | Way::NewMicrophone
            | Way::CutAndRestoredAtOnce
            | Way::AnnouncedCutEnded => {}
        }
        let mut rig = rig_muted(settings, admin, SAMPLE_RATE, 1);
        let stage = match scene.reducers {
            Reducers::Real => NoiseStage::patient(scene.level),
            Reducers::Delaying => delaying_stage(),
        };
        rig.worker.capture.replace_noise_stage(stage);
        rig.worker.capture.without_rejection = !scene.rejection;
        let right = Command::PriorityRight(PriorityRight::Granted);
        rig.commands.send(right).unwrap();
        if !matches!(scene.way, Way::PushToTalkKey | Way::PriorityKey) {
            rig.keys.push_to_talk.apply(InputEvent::Pressed);
        }
        if scene.way == Way::HeadsetRestoredAfterRest {
            let hidden = Command::LevelDisplay(LevelDisplay::Hidden);
            rig.commands.send(hidden).unwrap();
        }
        let len = (scene.way.closed_ms() + AFTER_MS + 400) * MS;
        Self {
            rig,
            scene,
            a: vowel(118.0, [310.0, 2_300.0, 3_000.0], len),
            b: vowel(240.0, [530.0, 1_840.0, 2_480.0], len),
            now: 0,
            opened: None,
            delivered: 0,
            edge: 0,
        }
    }

    /// What the microphone captures at `instant`.
    fn sound(&self, instant: usize) -> f32 {
        match self.opened {
            Some(opened) if instant >= opened => {
                if self.scene.b {
                    self.b[instant - opened]
                } else {
                    0.0
                }
            }
            Some(_) | None => match self.scene.before {
                Before::Silence => 0.0,
                Before::A => self.a[instant],
                Before::InvertedA => -self.a[instant],
            },
        }
    }

    fn wait(&mut self, samples: usize) {
        self.now += samples;
        let nanos = samples as u64 * 1_000_000 / MS as u64;
        self.rig.clock.advance(Duration::from_nanos(nanos));
    }

    /// The device delivers the 10 ms that end `DEVICE_DELAY_MS` ago.
    fn deliver(&mut self) {
        let end = self.now.saturating_sub(DEVICE_DELAY_MS * MS);
        let start = end.saturating_sub(BLOCK_SAMPLES);
        let samples: Vec<f32> = (start..end).map(|instant| self.sound(instant)).collect();
        let before = self
            .opened
            .map_or(samples.len(), |opened| opened.saturating_sub(start));
        self.delivered += samples.len();
        self.edge += before.min(samples.len());
        let age = Duration::from_millis(10 + DEVICE_DELAY_MS as u64);
        self.rig.mic.write_aged(&samples, Some(age), identity);
    }

    /// One step of the processing thread; the speaker plays 10 ms.
    fn step(&mut self) {
        assert_eq!(self.rig.worker.step(), Flow::Continue);
        self.rig.speaker.fill(&mut [0.0; BLOCK_SAMPLES], identity);
    }

    /// 10 ms of capture, then a step.
    fn run(&mut self, ms: usize) {
        for _ in 0..ms / 10 {
            self.wait(BLOCK_SAMPLES);
            self.deliver();
            self.step();
        }
    }

    /// "Advanced" is built on its own thread: waits for it, without letting
    /// the clock of the chain advance.
    #[cfg_attr(
        not(feature = "deepfilter"),
        allow(clippy::unused_self, clippy::needless_pass_by_ref_mut)
    )]
    fn wait_until_built(&mut self, level: NoiseReduction) {
        match level {
            NoiseReduction::Off | NoiseReduction::Standard => {}
            #[cfg(feature = "deepfilter")]
            NoiseReduction::Advanced => {
                let deadline = std::time::Instant::now() + Duration::from_secs(20);
                while !self.rig.worker.capture.advanced_ready() {
                    assert!(std::time::Instant::now() < deadline, "never built");
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
    }

    /// Silence until the level of the scene applies.
    fn reach_the_level(&mut self) {
        self.wait_until_built(self.scene.level);
        // At most the priming of "Advanced".
        for _ in 0..10 {
            if self.rig.worker.capture.applied_level() == self.scene.level {
                return;
            }
            // Whole frames: the frames always fall at the same place.
            self.rig.mic.write(&[0.0; FRAME_SAMPLES], identity);
            self.delivered += FRAME_SAMPLES;
            self.edge += FRAME_SAMPLES;
            self.step();
        }
        panic!("{:?} never applied", self.scene.level);
    }

    /// Chooses the levels of the scene, 50 ms apart.
    fn change_levels(&mut self) {
        for level in self.scene.then {
            let command = Command::NoiseReduction(*level);
            self.rig.commands.send(command).unwrap();
            self.step();
            self.wait_until_built(*level);
            self.run(50);
        }
    }

    /// Sends what opens the microphone, 3.7 ms after a delivery.
    fn open(&mut self) {
        let send = |rig: &Rig, command| rig.commands.send(command).unwrap();
        match self.scene.way {
            Way::MicButton | Way::HeadsetRestored => {
                send(&self.rig, Command::Mute(MuteState::Open));
            }
            Way::HeadsetRestoredAfterRest => {
                assert_eq!(*self.rig.level.borrow(), Level::SILENCE, "no rest");
                send(&self.rig, Command::Mute(MuteState::Open));
            }
            Way::AdminMuteLifted => send(&self.rig, Command::AdminMute(AdminMute::Free)),
            Way::PushToTalkKey => self.rig.keys.push_to_talk.apply(InputEvent::Pressed),
            Way::PriorityKey => self.rig.keys.priority_speaker.apply(InputEvent::Pressed),
            Way::ChainStart => {}
            Way::NewMicrophone => self.plug_a_new_microphone(),
            Way::CutAndRestoredAtOnce => {
                send(&self.rig, Command::Mute(MuteState::MicMuted));
                send(&self.rig, Command::Mute(MuteState::Open));
            }
            Way::AnnouncedCutEnded => {
                let ticket = self.rig.keys.cuts().announce();
                self.step();
                drop(ticket);
            }
        }
        self.rig.sent();
        self.opened = Some(self.now);
    }

    /// The new microphone already captured A before being plugged in.
    fn plug_a_new_microphone(&mut self) {
        let clock = Arc::new(self.rig.clock.clone());
        let second = DeviceChoice::Device("fake:b".into());
        let link = self
            .rig
            .devices
            .open_input(&second, clock, CallLength::System)
            .unwrap();
        let Ok(FakeStream::Input { sink, .. }) = self.rig.streams.try_recv() else {
            panic!("microphone expected");
        };
        self.rig.mic = sink;
        // The end of a block that the old one did not finish is lost with it.
        self.edge -= self.delivered % BLOCK_SAMPLES;
        for _ in 0..BUFFERED_MS / 10 {
            self.wait(BLOCK_SAMPLES);
            self.deliver();
        }
        self.rig.commands.send(Command::Input(link)).unwrap();
    }
}

impl Scene {
    /// Plays the scene on a new chain.
    pub(super) fn play(self) -> Heard {
        let mut take = Take::new(self);
        if self.way == Way::ChainStart {
            take.wait_until_built(self.level);
            for _ in 0..BUFFERED_MS / 10 {
                take.wait(BLOCK_SAMPLES);
                take.deliver();
            }
        } else {
            take.reach_the_level();
            take.run(self.way.closed_ms());
        }
        // The opening falls within a block.
        take.wait(178);
        take.open();
        take.step();
        take.wait(BLOCK_SAMPLES - 178);
        take.deliver();
        take.step();
        take.change_levels();
        take.run(AFTER_MS);
        let until = take.opened.unwrap_or(0);
        Heard::new(&take.rig.sent(), take.edge, take.a[..until].to_vec())
    }
}

/// "Standard" replaced by a pure delay.
fn delaying_stage() -> NoiseStage {
    NoiseStage::with(
        NoiseReduction::Standard,
        || Box::new(Delayed::new(FAKE_BLOCKS)),
        #[cfg(feature = "deepfilter")]
        crate::audio::denoise::fakes::failing().build,
        #[cfg(feature = "deepfilter")]
        crate::audio::denoise::REPLY_TIMEOUT,
    )
}
