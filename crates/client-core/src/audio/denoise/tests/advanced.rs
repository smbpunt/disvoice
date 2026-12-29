//! "Advanced" on its real thread: construction off the audio path, priming,
//! takeover, giving up a failed, frozen or crashed reducer. The fake
//! reducers are driven by the test; the waits are on
//! conditions, with a generous delay, never on durations. What depends on
//! time is in `late.rs`.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::*;
use crate::audio::clock::ManualClock;
use crate::audio::denoise::advanced::{Host as _, Job, WARMUP_BLOCKS};
use crate::audio::denoise::fakes::{FakeBuild, Recorder, failing, stalling};
use crate::audio::test_signals::{rms, white_noise};

/// Response delay when the reducer must always answer: generous,
/// so that a loaded CI machine never makes it give up.
const PATIENT: Duration = Duration::from_secs(10);

/// Maximum wait for a condition that depends on another thread.
const DEADLINE: Duration = Duration::from_secs(20);

const N: usize = BLOCK_SAMPLES;

fn stage_with(level: NoiseReduction, fake: &FakeBuild, timeout: Duration) -> NoiseStage {
    NoiseStage::with(level, || Box::new(Scale(0.5)), fake.advanced(timeout))
}

/// Passes constant blocks until `done` is true; returns the
/// outputs. Brief pause between two blocks: we are waiting for another thread.
fn run_until(stage: &mut NoiseStage, value: f32, done: impl Fn(&NoiseStage) -> bool) -> Vec<f32> {
    let deadline = Instant::now() + DEADLINE;
    let mut output = Vec::new();
    loop {
        output.extend(processed(stage, value));
        if done(stage) {
            return output;
        }
        assert!(Instant::now() < deadline, "condition never reached");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// F126, change during a call: while construction is
/// held, RNNoise filters without waiting; then the switch is a
/// crossfade, and the reducer that is left is returned.
#[test]
fn advanced_loads_off_the_audio_path_then_takes_over_smoothly() {
    let (fake, go) = FakeBuild::gated(|| Box::new(Scale(0.25)));
    let mut stage = stage_with(NoiseReduction::Standard, &fake, PATIENT);
    let mut output = processed(&mut stage, 0.4).to_vec();
    stage.set(NoiseReduction::Advanced);
    for _ in 0..50 {
        output.extend(processed(&mut stage, 0.4));
    }
    assert!(output.iter().all(|sample| *sample == 0.2));
    assert_eq!(stage.status(), NoiseStatus::AsChosen);
    go.send(()).expect("feu vert");
    output.extend(run_until(&mut stage, 0.4, |stage| {
        stage.applied() == NoiseReduction::Advanced
    }));
    output.extend(processed(&mut stage, 0.4));
    assert_eq!(output.last(), Some(&0.1));
    assert!(largest_step(&output) <= 0.1 / N as f32 + 1e-6);

    stage.set(NoiseReduction::Standard);
    assert!(stage.advanced.is_ready());
    processed(&mut stage, 0.4);
    assert!(!stage.advanced.is_ready());
    assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    assert_eq!(fake.count(), 1);
}

/// Priming then takeover: each block reaches the stateful "Advanced"
/// reducer only once, in order, with no block replayed at takeover.
#[test]
fn each_block_reaches_advanced_once_in_order() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&seen);
    let (fake, go) = FakeBuild::gated(move || Box::new(Recorder(Arc::clone(&recorded))));
    let mut stage = stage_with(NoiseReduction::Standard, &fake, PATIENT);
    stage.set(NoiseReduction::Advanced);
    go.send(()).expect("feu vert");
    let deadline = Instant::now() + DEADLINE;
    let (mut index, mut relayed) = (0.0, 0);
    while relayed < 10 {
        let mut block = [index; N];
        stage.process(&mut block);
        index += 1.0;
        if stage.applied() == NoiseReduction::Advanced {
            relayed += 1;
        } else {
            assert!(Instant::now() < deadline, "\"Advanced\" never applied");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let seen = seen.lock().expect("fake's log").clone();
    assert!(seen.len() >= WARMUP_BLOCKS + 10, "{seen:?}");
    assert!(
        seen.windows(2).all(|pair| pair[1] == pair[0] + 1.0),
        "blocks received: {seen:?}"
    );
    assert_eq!(seen.last(), Some(&(index - 1.0)));
}

/// Construction failed: "Standard" stays applied, the state says so, and
/// nothing is retried before "Advanced" is chosen again (F126), even though it
/// already was.
#[test]
fn a_failed_load_keeps_standard_and_is_reported() {
    let fake = failing();
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    assert_eq!(stage.applied(), NoiseReduction::Standard);
    let failed = |stage: &NoiseStage| stage.status() == NoiseStatus::AdvancedFailed;
    let output = run_until(&mut stage, 0.4, failed);
    assert!(output.iter().all(|sample| *sample == 0.2));
    for _ in 0..20 {
        assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    }
    assert_eq!(fake.count(), 1, "no new attempt by itself");
    let cause = stage.advanced.cause().expect("cause kept").to_string();
    assert!(cause.contains("unreadable model"), "{cause}");

    stage.set(NoiseReduction::Advanced);
    assert_eq!(stage.status(), NoiseStatus::AsChosen);
    run_until(&mut stage, 0.4, failed);
    assert_eq!(fake.count(), 2, "new attempt, same level");

    stage.set(NoiseReduction::Off);
    assert_eq!(stage.status(), NoiseStatus::AsChosen);
    processed(&mut stage, 0.4);
    stage.set(NoiseReduction::Advanced);
    run_until(&mut stage, 0.4, failed);
    assert_eq!(fake.count(), 3, "new attempt at the new choice");
}

/// Level left before construction finished: it is given up.
#[test]
fn an_abandoned_load_leaves_the_chosen_level() {
    let (fake, go) = FakeBuild::gated(|| Box::new(Scale(0.25)));
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    stage.set(NoiseReduction::Off);
    processed(&mut stage, 0.4);
    let _ = go.send(());
    for _ in 0..20 {
        assert_eq!(processed(&mut stage, 0.4), [0.4; N]);
        assert!(!stage.advanced_ready());
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Reducer that freezes in the middle of a call: the blocks are returned by
/// RNNoise, the reducer is given up once it has been silent for long enough,
/// its late response is never taken for that of a later block, and nothing is
/// retried.
#[test]
fn a_frozen_advanced_denoiser_is_dropped_for_standard() {
    let clock = ManualClock::default();
    let (fake, release) = stalling(WARMUP_BLOCKS + 3);
    let advanced = fake.on_clock(Duration::from_millis(200), Arc::new(clock.clone()));
    let mut stage = NoiseStage::with(NoiseReduction::Standard, || Box::new(Scale(0.5)), advanced);
    stage.set(NoiseReduction::Advanced);
    run_until(&mut stage, 0.4, |stage| {
        stage.applied() == NoiseReduction::Advanced
    });
    run_until(&mut stage, 0.4, |stage| {
        stage.applied() == NoiseReduction::Standard
    });
    // Asked to forget while it is frozen: its queue holds it.
    stage.forget();
    assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    stage.forget();
    assert_eq!(stage.status(), NoiseStatus::AsChosen);
    for _ in 0..50 {
        clock.advance(Duration::from_millis(10));
        assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    }
    assert_eq!(stage.status(), NoiseStatus::AdvancedTooSlow);
    let _ = release.send(());
    for _ in 0..20 {
        assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    }
    assert_eq!(stage.status(), NoiseStatus::AdvancedTooSlow);
    assert_eq!(fake.count(), 1);
}

/// F447: a reducer stalled just after an opening, the microphone opening once
/// more meanwhile: its queue has room for it, it is late and not lost.
#[test]
fn two_openings_during_a_stall_do_not_lose_the_reducer() {
    let (fake, release) = stalling(WARMUP_BLOCKS);
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, Duration::from_millis(200));
    let deadline = Instant::now() + DEADLINE;
    while !stage.advanced_ready() {
        assert!(Instant::now() < deadline, "never built");
        std::thread::sleep(Duration::from_millis(1));
    }
    for _ in 0..WARMUP_BLOCKS {
        processed(&mut stage, 0.4);
    }
    // Forgetting stalls: neither it nor the block that follows is taken.
    stage.forget();
    processed(&mut stage, 0.4);
    stage.forget();
    stage.forget();
    assert_eq!(stage.status(), NoiseStatus::AsChosen);
    drop(release);
    run_until(&mut stage, 0.4, |stage| {
        stage.applied() == NoiseReduction::Advanced
    });
    assert_eq!(fake.count(), 1);
}

/// Same, the thread having taken nothing yet: everything that can wait for it
/// fits in its queue.
#[test]
fn the_queue_holds_all_that_a_stalled_thread_can_owe() {
    let (fake, go) = FakeBuild::gated(|| Box::new(Scale(0.25)));
    let mut hosted = fake.host().start().expect("thread");
    hosted.send(Job::Forget).expect("first opening");
    hosted.send(Job::Denoise([0.4; N])).expect("late block");
    hosted.send(Job::Forget).expect("second opening");
    go.send(()).expect("construction awaited");
    let answer = hosted.answer(PATIENT).expect("reducer alive");
    assert_eq!(answer, Some([0.1; N]));
}

/// Reducer that panics on the first block (like libDF on a serious error).
struct Panicking;

impl Denoiser for Panicking {
    fn denoise(&mut self, _: &mut [f32; BLOCK_SAMPLES]) {
        panic!("hosted reducer test panic");
    }

    fn delay(&self) -> usize {
        0
    }
}

/// Reducer thread stopped (panic): no blocking, "Standard" is
/// applied instead of the raw signal, and what the panic said is kept.
#[test]
fn a_crashed_advanced_denoiser_falls_back_to_standard() {
    let fake = FakeBuild::new(|| Ok(Box::new(Panicking)));
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    let output = run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedFailed
    });
    assert!(output.iter().all(|sample| *sample == 0.2));
    assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    let cause = stage.advanced.cause().expect("cause kept").to_string();
    assert!(cause.contains("hosted reducer test panic"), "{cause}");
}

/// Same panic; says when its thread is over, its message sent.
struct PanickingLast(mpsc::Sender<()>);

impl Denoiser for PanickingLast {
    fn denoise(&mut self, block: &mut Block) {
        Panicking.denoise(block);
    }

    fn delay(&self) -> usize {
        0
    }
}

impl Drop for PanickingLast {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

/// A panic while it forgets is only noticed at the next block, the thread being
/// gone: what it said is kept too.
#[test]
fn a_reducer_that_crashes_while_forgetting_says_why() {
    let (over, thread) = mpsc::channel();
    let over = Mutex::new(over);
    let fake = FakeBuild::new(move || {
        let over = over.lock().expect("fake's queue").clone();
        Ok(Box::new(PanickingLast(over)))
    });
    let mut hosted = fake.host().start().expect("thread");
    hosted.send(Job::Forget).expect("thread alive");
    thread.recv_timeout(DEADLINE).expect("never stopped");
    let cause = loop {
        // Its queue closes just after.
        std::thread::sleep(Duration::from_millis(5));
        if let Err(cause) = hosted.send(Job::Forget) {
            break cause.to_string();
        }
    };
    assert!(cause.contains("hosted reducer test panic"), "{cause}");
}

/// Reducer that fails from its nth block on, like libDF on an error: it
/// lets the block through untouched.
struct Failing(usize);

impl Denoiser for Failing {
    fn denoise(&mut self, block: &mut Block) {
        self.0 = self.0.saturating_sub(1);
        if self.0 > 0 {
            Scale(0.25).denoise(block);
        }
    }

    fn delay(&self) -> usize {
        0
    }

    fn failure(&self) -> Option<&str> {
        (self.0 == 0).then_some("inference test error")
    }
}

/// A reducer that no longer works is not shown as applied (F126): the raw
/// signal never goes out under its name.
#[test]
fn an_advanced_denoiser_that_fails_falls_back_to_standard() {
    let fake = FakeBuild::new(|| Ok(Box::new(Failing(WARMUP_BLOCKS + 3))));
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    let output = run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedFailed
    });
    assert!(output.contains(&0.1), "never applied");
    assert!(output.iter().all(|sample| *sample <= 0.2));
    assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    let cause = stage.advanced.cause().expect("cause kept").to_string();
    assert!(cause.contains("inference test error"), "{cause}");
}

/// A panic during the construction is reported like a failure.
#[test]
fn a_construction_that_panics_falls_back_to_standard() {
    let fake = FakeBuild::new(|| panic!("construction test panic"));
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedFailed
    });
    let cause = stage.advanced.cause().expect("cause kept").to_string();
    assert!(cause.contains("construction test panic"), "{cause}");
}

/// The real DeepFilterNet, chosen during a call on noise: no invalid
/// sample, then more than 10 dB less noise.
#[test]
fn real_deepfilter_chosen_mid_call() {
    let mut stage = NoiseStage::with(
        NoiseReduction::Standard,
        || Box::new(Rnnoise::new()),
        deepfilter::advanced(PATIENT),
    );
    let noise = white_noise(0.05, 48_000, 8);
    let blocks = noise.as_chunks::<BLOCK_SAMPLES>().0;
    stage.set(NoiseReduction::Advanced);
    let deadline = Instant::now() + DEADLINE;
    let mut output = Vec::new();
    for chunk in blocks.iter().cycle() {
        let mut block = *chunk;
        stage.process(&mut block);
        output.extend_from_slice(&block);
        if stage.applied() == NoiseReduction::Advanced {
            break;
        }
        assert!(Instant::now() < deadline, "\"Advanced\" never ready");
        std::thread::sleep(Duration::from_millis(1));
    }
    for chunk in blocks {
        let mut block = *chunk;
        stage.process(&mut block);
        output.extend_from_slice(&block);
    }
    assert!(output.iter().all(|sample| sample.is_finite()));
    let tail = &output[output.len() - 24_000..];
    let reduction_db = 20.0 * (rms(&noise[24_000..]) / rms(tail)).log10();
    assert!(reduction_db > 10.0, "reduction of {reduction_db} dB");
}
