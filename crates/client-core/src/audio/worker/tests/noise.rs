//! Frozen "Advanced" reducer: the processing thread, which also feeds
//! the speaker and reads the commands, does not wait for it.

use std::sync::Mutex;
use std::time::Instant;

use super::*;
use crate::audio::denoise::fakes::{Scale, Simulated, stalling};
use crate::audio::denoise::{NoiseStage, REPLY_PATIENCE};

/// Maximum wait for a condition that depends on another thread.
const DEADLINE: Duration = Duration::from_secs(20);

/// "Advanced" stage ("Standard" lets the signal through) whose
/// reducer, built, freezes from its first block. The returned queue
/// releases it; as long as it lives, it stays frozen.
fn frozen_stage(clock: &ManualClock) -> (NoiseStage, std_mpsc::Sender<()>) {
    let (fake, release) = stalling(0);
    let mut stage = NoiseStage::with(
        NoiseReduction::Advanced,
        || Box::new(Scale(1.0)),
        fake.on_clock(REPLY_PATIENCE, Arc::new(clock.clone())),
    );
    let deadline = Instant::now() + DEADLINE;
    while !stage.advanced_ready() {
        assert!(Instant::now() < deadline, "reducer never built");
        std::thread::sleep(Duration::from_millis(1));
    }
    (stage, release)
}

/// The voice keeps going out, and the interface learns that "Advanced" has
/// stopped, and why.
#[test]
fn a_frozen_advanced_denoiser_does_not_hold_the_voice() {
    let mut rig = rig(plain_settings(), 48_000, 1);
    let (stage, _release) = frozen_stage(&rig.clock);
    rig.worker.capture.replace_noise_stage(stage);
    rig.speak(440.0, 0.3, 600);
    assert_eq!(*rig.noise.borrow(), NoiseStatus::AdvancedTooSlow);
    let frames = rig.sent().len();
    assert!(frames >= 20, "{frames} frames in 600 ms");
}

/// The engine's stop succeeds even if the reducer stays frozen.
#[test]
fn stop_ends_the_worker_despite_a_frozen_denoiser() {
    let mut rig = rig(plain_settings(), 48_000, 1);
    let (stage, _release) = frozen_stage(&rig.clock);
    // The start of the chain is an opening: only what is captured after it
    // goes out.
    assert_eq!(rig.worker.step(), Flow::Continue);
    rig.worker.capture.replace_noise_stage(stage);
    rig.clock.advance(Duration::from_millis(150));
    rig.mic
        .write(&sine_at(440.0, 0.3, 48_000 * 150 / 1000, 48_000), identity);
    let Rig {
        worker,
        commands,
        outgoing,
        ..
    } = rig;
    let (done_tx, done) = std_mpsc::channel();
    std::thread::spawn(move || {
        worker.run();
        let _ = done_tx.send(());
    });
    let deadline = Instant::now() + DEADLINE;
    while outgoing.is_empty() {
        assert!(Instant::now() < deadline, "no frame sent");
        std::thread::sleep(Duration::from_millis(1));
    }
    commands.send(Command::Stop).expect("thread de traitement");
    done.recv_timeout(DEADLINE)
        .expect("processing thread never stopped");
}

/// Speaker that reads 5 ms every 5 ms, whatever the processing thread does.
struct Listener {
    source: PlaybackSource,
    read: Duration,
    starved: usize,
}

impl Listener {
    fn catch_up(&mut self, now: Duration) {
        while self.read + Duration::from_millis(5) <= now {
            self.read += Duration::from_millis(5);
            self.starved += usize::from(!self.source.fill_written(&mut [0.0; 240]));
        }
    }
}

/// "Advanced" answers just in time, and the microphone delivers three blocks
/// at once: the speaker is fed between them.
#[test]
fn a_slow_advanced_never_leaves_the_speaker_without_sound() {
    let mut rig = rig(plain_settings(), 48_000, 1);
    let machine = Simulated::new(rig.clock.clone(), || Box::new(Scale(1.0)));
    let level = NoiseReduction::Advanced;
    let stage = NoiseStage::with(level, || Box::new(Scale(1.0)), machine.advanced());
    rig.worker.capture.replace_noise_stage(stage);
    let link = rig.devices.open_output(&DeviceChoice::SystemDefault);
    rig.commands.send(Command::Output(link.unwrap())).unwrap();
    let Ok(FakeStream::Output { source, .. }) = rig.streams.try_recv() else {
        panic!("speaker expected");
    };
    let (read, starved) = (Duration::ZERO, 0);
    let listener = Arc::new(Mutex::new(Listener {
        source,
        read,
        starved,
    }));
    let (clock, speaker) = (rig.clock.clone(), Arc::clone(&listener));
    machine.while_awaited(move || speaker.lock().unwrap().catch_up(clock.now()));

    let mut delivered = Duration::ZERO;
    let mut warm = false;
    while rig.clock.now() < Duration::from_secs(3) {
        if rig.clock.now() >= delivered + 3 * TICK {
            delivered += 3 * TICK;
            rig.mic.write(&[0.1; 3 * BLOCK_SAMPLES], identity);
        }
        assert_eq!(rig.worker.step(), Flow::Continue);
        rig.clock.advance(POLL);
        listener.lock().unwrap().catch_up(rig.clock.now());
        if !warm && rig.clock.now() >= Duration::from_millis(300) {
            warm = true;
            assert_eq!(rig.worker.capture.applied_level(), level);
            machine.takes(REPLY_PATIENCE);
            listener.lock().unwrap().starved = 0;
        }
    }
    assert_eq!(rig.worker.capture.applied_level(), level);
    assert_eq!(listener.lock().unwrap().starved, 0);
}

/// F126: the level clicked again, another microphone or another voice channel
/// tries again; the interface follows.
#[test]
fn advanced_is_tried_again_on_a_click_a_new_microphone_and_a_new_channel() {
    let mut rig = rig(plain_settings(), 48_000, 1);
    let machine = Simulated::new(rig.clock.clone(), || Box::new(Scale(1.0)));
    let level = NoiseReduction::Advanced;
    let stage = NoiseStage::with(level, || Box::new(Scale(1.0)), machine.advanced());
    rig.worker.capture.replace_noise_stage(stage);
    rig.speak(440.0, 0.3, 100);
    machine.kill();
    rig.speak(440.0, 0.3, 100);
    assert_eq!(*rig.noise.borrow(), NoiseStatus::AdvancedFailed);

    rig.commands.send(Command::NoiseReduction(level)).unwrap();
    rig.speak(440.0, 0.3, 100);
    assert_eq!(*rig.noise.borrow(), NoiseStatus::AsChosen);
    assert_eq!(rig.worker.capture.applied_level(), level);

    machine.kill();
    rig.speak(440.0, 0.3, 100);
    assert_eq!(*rig.noise.borrow(), NoiseStatus::AdvancedFailed);
    let clock = Arc::new(rig.clock.clone());
    let second = DeviceChoice::Device("fake:b".into());
    let link = rig.devices.open_input(&second, clock).unwrap();
    let Ok(FakeStream::Input { sink, .. }) = rig.streams.try_recv() else {
        panic!("microphone expected");
    };
    rig.mic = sink;
    rig.commands.send(Command::Input(link)).unwrap();
    rig.speak(440.0, 0.3, 100);
    assert_eq!(*rig.noise.borrow(), NoiseStatus::AsChosen);
    assert_eq!(rig.worker.capture.applied_level(), level);

    machine.kill();
    rig.speak(440.0, 0.3, 100);
    assert_eq!(*rig.noise.borrow(), NoiseStatus::AdvancedFailed);
    rig.commands.send(Command::ChannelChanged).unwrap();
    rig.speak(440.0, 0.3, 100);
    assert_eq!(*rig.noise.borrow(), NoiseStatus::AsChosen);
    assert_eq!(machine.builds(), 4);
}
