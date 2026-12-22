//! Tests of the noise reduction stage: level choice, crossfade at
//! the change. "Advanced" is tested in `tests/advanced.rs`.

#[cfg(feature = "deepfilter")]
mod advanced;

use super::fakes::{Delayed, Scale};
use super::*;

#[cfg(feature = "deepfilter")]
fn plain_stage(level: NoiseReduction) -> NoiseStage {
    let fake = fakes::FakeBuild::new(|| Ok(Box::new(Scale(0.25))));
    NoiseStage::with(
        level,
        || Box::new(Scale(0.5)),
        fake.build,
        hosted::REPLY_TIMEOUT,
    )
}

#[cfg(not(feature = "deepfilter"))]
fn plain_stage(level: NoiseReduction) -> NoiseStage {
    NoiseStage::with(level, || Box::new(Scale(0.5)))
}

/// A constant block passed through the stage.
fn processed(stage: &mut NoiseStage, value: f32) -> [f32; BLOCK_SAMPLES] {
    let mut block = [value; BLOCK_SAMPLES];
    stage.process(&mut block);
    block
}

/// Largest gap between two neighbouring samples.
fn largest_step(samples: &[f32]) -> f32 {
    samples
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn the_level_chooses_whether_the_denoiser_runs() {
    let mut stage = plain_stage(NoiseReduction::Off);
    assert_eq!(processed(&mut stage, 0.4), [0.4; BLOCK_SAMPLES]);
    stage.set(NoiseReduction::Standard);
    processed(&mut stage, 0.4);
    assert_eq!(processed(&mut stage, 0.4), [0.2; BLOCK_SAMPLES]);
    stage.set(NoiseReduction::Off);
    processed(&mut stage, 0.4);
    assert_eq!(processed(&mut stage, 0.4), [0.4; BLOCK_SAMPLES]);
    assert_eq!(stage.status(), NoiseStatus::AsChosen);
}

/// Level change: crossfade over one block, without a jump in the signal.
#[test]
fn a_level_change_fades_over_one_block_without_a_jump() {
    let mut stage = plain_stage(NoiseReduction::Off);
    let mut output = processed(&mut stage, 0.4).to_vec();
    stage.set(NoiseReduction::Standard);
    output.extend(processed(&mut stage, 0.4));
    output.extend(processed(&mut stage, 0.4));
    assert!(largest_step(&output) <= 0.2 / BLOCK_SAMPLES as f32 + 1e-6);
    assert_eq!(output[2 * BLOCK_SAMPLES - 1], 0.2);
}

/// Stage at "Standard" whose reducer hands back what it hears later.
fn remembering_stage() -> NoiseStage {
    NoiseStage::with(
        NoiseReduction::Standard,
        || Box::new(Delayed::new(3)),
        #[cfg(feature = "deepfilter")]
        fakes::failing().build,
        #[cfg(feature = "deepfilter")]
        hosted::REPLY_TIMEOUT,
    )
}

/// F447: what the reducer remembers is pushed out. Witness: without that, it
/// comes back.
#[test]
fn a_reducer_told_to_forget_hands_back_nothing_it_heard() {
    for forgetting in [false, true] {
        let mut stage = remembering_stage();
        for _ in 0..5 {
            processed(&mut stage, 0.5);
        }
        if forgetting {
            stage.forget();
        }
        let after: Vec<f32> = (0..3).flat_map(|_| processed(&mut stage, 0.0)).collect();
        let loudest = after
            .iter()
            .fold(0.0_f32, |most, sample| most.max(sample.abs()));
        let expected = if forgetting {
            0.0..=FORGET_AMPLITUDE
        } else {
            0.5..=0.5
        };
        assert!(expected.contains(&loudest), "{forgetting}: {loudest}");
    }
}

/// F447: "Standard" that takes over again does not remember the last time.
#[test]
fn standard_starts_afresh_when_it_takes_over() {
    let mut stage = remembering_stage();
    for _ in 0..5 {
        processed(&mut stage, 0.5);
    }
    stage.set(NoiseReduction::Off);
    processed(&mut stage, 0.0);
    processed(&mut stage, 0.0);
    stage.set(NoiseReduction::Standard);
    for _ in 0..5 {
        assert_eq!(processed(&mut stage, 0.0), [0.0; BLOCK_SAMPLES]);
    }
}
