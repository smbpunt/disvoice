//! "Advanced": construction off the audio path, priming, takeover,
//! giving up a failed, slow or frozen reducer. The fake
//! reducers are driven by the test; the waits are on
//! conditions, with a generous delay, never on durations.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;
use crate::audio::denoise::fakes::{FakeBuild, Recorder, failing, stalling};
use crate::audio::test_signals::{rms, white_noise};

/// Response delay when the reducer must always answer: generous,
/// so that a loaded CI machine never makes it give up.
const PATIENT: Duration = Duration::from_secs(10);

/// Response delay of the tests where the reducer freezes: long enough for
/// the blocks it answers, short enough not to drag on.
const STALL_TIMEOUT: Duration = Duration::from_secs(2);

/// Maximum wait for a condition that depends on another thread.
const DEADLINE: Duration = Duration::from_secs(20);

const N: usize = BLOCK_SAMPLES;

fn stage_with(level: NoiseReduction, fake: &FakeBuild, timeout: Duration) -> NoiseStage {
    NoiseStage::with(
        level,
        || Box::new(Scale(0.5)),
        Arc::clone(&fake.build),
        timeout,
    )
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
    assert!(stage.advanced.slot.is_ready());
    processed(&mut stage, 0.4);
    assert!(matches!(stage.advanced.slot, hosted::Slot::Empty));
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
/// nothing is retried before a new level choice.
#[test]
fn a_failed_load_keeps_standard_and_is_reported() {
    let fake = failing();
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    assert_eq!(stage.applied(), NoiseReduction::Standard);
    let output = run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedUnavailable
    });
    assert!(output.iter().all(|sample| *sample == 0.2));
    for _ in 0..20 {
        assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    }
    stage.set(NoiseReduction::Advanced);
    assert_eq!(stage.status(), NoiseStatus::AdvancedUnavailable);
    assert_eq!(fake.count(), 1, "no new attempt");

    stage.set(NoiseReduction::Off);
    assert_eq!(stage.status(), NoiseStatus::AsChosen);
    processed(&mut stage, 0.4);
    stage.set(NoiseReduction::Advanced);
    run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedUnavailable
    });
    assert_eq!(fake.count(), 2, "new attempt at the new choice");
}

/// Level left before construction finished: it is given up.
#[test]
fn an_abandoned_load_leaves_the_chosen_level() {
    let (fake, _go) = FakeBuild::gated(|| Box::new(Scale(0.25)));
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    stage.set(NoiseReduction::Off);
    processed(&mut stage, 0.4);
    assert!(matches!(stage.advanced.slot, hosted::Slot::Empty));
    assert_eq!(processed(&mut stage, 0.4), [0.4; N]);
}

/// Reducer that freezes in the middle of a call: the current block is returned by
/// RNNoise after the delay, the reducer is given up, its late response
/// is never taken for that of a later block, and nothing is
/// retried.
#[test]
fn a_slow_advanced_denoiser_is_dropped_for_standard() {
    let (fake, release) = stalling(WARMUP_BLOCKS + 3);
    let mut stage = stage_with(NoiseReduction::Standard, &fake, STALL_TIMEOUT);
    stage.set(NoiseReduction::Advanced);
    run_until(&mut stage, 0.4, |stage| {
        stage.applied() == NoiseReduction::Advanced
    });
    let output = run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedUnavailable
    });
    assert_eq!(output[output.len() - N..], [0.2; N]);
    assert_eq!(stage.applied(), NoiseReduction::Standard);
    release.send(()).expect("late response");
    for _ in 0..20 {
        assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    }
    assert_eq!(stage.status(), NoiseStatus::AdvancedUnavailable);
    assert_eq!(fake.count(), 1);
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
/// applied instead of the raw signal.
#[test]
fn a_crashed_advanced_denoiser_falls_back_to_standard() {
    let fake = FakeBuild::new(|| Ok(Box::new(Panicking)));
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    let output = run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedUnavailable
    });
    assert!(output.iter().all(|sample| *sample == 0.2));
    assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
}

/// The model of `Disvoice.app` missing or damaged: "Standard" is applied and
/// the state says so, whether libDF returns an error or panics (archive
/// without the model).
#[test]
fn a_missing_or_damaged_model_file_keeps_standard() {
    let dir = tempfile::tempdir().expect("folder");
    let damaged = dir.path().join("damaged");
    std::fs::write(&damaged, [0x5a; 4096]).expect("damaged file");
    let empty = dir.path().join("empty");
    let file = std::fs::File::create(&empty).expect("empty archive");
    let mut archive = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
    std::io::Write::write_all(&mut archive, &[0; 1024]).expect("end of a tar");
    archive.finish().expect("empty archive");
    for file in [dir.path().join("missing"), damaged, empty] {
        let fake = FakeBuild::new(move || {
            let model = model::bundle::read(&file)?;
            Ok(Box::new(DeepFilter::with_model(model)?))
        });
        let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
        let output = run_until(&mut stage, 0.4, |stage| {
            stage.status() == NoiseStatus::AdvancedUnavailable
        });
        assert!(output.iter().all(|sample| *sample == 0.2));
        assert_eq!(fake.count(), 1);
    }
}

/// The real DeepFilterNet, chosen during a call on noise: no invalid
/// sample, then more than 10 dB less noise.
#[test]
fn real_deepfilter_chosen_mid_call() {
    let build: Build = Arc::new(deepfilter::build);
    let mut stage = NoiseStage::with(
        NoiseReduction::Standard,
        || Box::new(Rnnoise::new()),
        build,
        PATIENT,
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
