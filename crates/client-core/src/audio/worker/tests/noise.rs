//! Frozen "Advanced" reducer: the processing thread, which also feeds
//! the speaker and reads the commands, does not wait for it beyond the delay.

use std::time::Instant;

use super::*;
use crate::audio::denoise::fakes::{Scale, stalling};
use crate::audio::denoise::{NoiseStage, REPLY_TIMEOUT};

/// Maximum wait for a condition that depends on another thread.
const DEADLINE: Duration = Duration::from_secs(20);

/// "Advanced" stage ("Standard" lets the signal through) whose
/// reducer, built, freezes from its first block. The returned queue
/// releases it; as long as it lives, it stays frozen.
fn frozen_stage() -> (NoiseStage, std_mpsc::Sender<()>) {
    let (fake, release) = stalling(0);
    let mut stage = NoiseStage::with(
        NoiseReduction::Advanced,
        || Box::new(Scale(1.0)),
        fake.build,
        REPLY_TIMEOUT,
    );
    let deadline = Instant::now() + DEADLINE;
    while !stage.advanced_ready() {
        assert!(Instant::now() < deadline, "reducer never built");
        std::thread::sleep(Duration::from_millis(1));
    }
    (stage, release)
}

/// The voice keeps going out, and the interface learns that "Advanced" is
/// unavailable.
#[test]
fn a_frozen_advanced_denoiser_does_not_hold_the_voice() {
    let mut rig = rig(plain_settings(), 48_000, 1);
    let (stage, _release) = frozen_stage();
    rig.worker.capture.replace_noise_stage(stage);
    rig.speak(440.0, 0.3, 500);
    assert_eq!(*rig.noise.borrow(), NoiseStatus::AdvancedUnavailable);
    let frames = rig.sent().len();
    assert!(frames >= 15, "{frames} trames en 500 ms");
}

/// The engine's stop succeeds even if the reducer stays frozen.
#[test]
fn stop_ends_the_worker_despite_a_frozen_denoiser() {
    let mut rig = rig(plain_settings(), 48_000, 1);
    let (stage, _release) = frozen_stage();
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
        noise,
        mut outgoing,
        ..
    } = rig;
    let (done_tx, done) = std_mpsc::channel();
    std::thread::spawn(move || {
        worker.run();
        let _ = done_tx.send(());
    });
    let deadline = Instant::now() + DEADLINE;
    while *noise.borrow() != NoiseStatus::AdvancedUnavailable {
        assert!(Instant::now() < deadline, "reducer never given up");
        std::thread::sleep(Duration::from_millis(1));
    }
    commands.send(Command::Stop).expect("thread de traitement");
    done.recv_timeout(DEADLINE)
        .expect("processing thread never stopped");
    assert!(outgoing.try_recv().is_ok(), "no frame sent");
}
