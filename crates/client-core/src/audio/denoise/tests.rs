//! Tests de l'étage de réduction de bruit : choix du niveau, fondu au
//! changement. « Avancée » est testée dans `tests/advanced.rs`.

#[cfg(feature = "deepfilter")]
mod advanced;

use super::fakes::Scale;
use super::*;

#[cfg(feature = "deepfilter")]
fn plain_stage(level: NoiseReduction) -> NoiseStage {
    let fake = fakes::FakeBuild::new(|| Ok(Box::new(Scale(0.25))));
    NoiseStage::with(
        level,
        Box::new(Scale(0.5)),
        fake.build,
        hosted::REPLY_TIMEOUT,
    )
}

#[cfg(not(feature = "deepfilter"))]
fn plain_stage(level: NoiseReduction) -> NoiseStage {
    NoiseStage::with(level, Box::new(Scale(0.5)))
}

/// Un bloc constant passé dans l'étage.
fn processed(stage: &mut NoiseStage, value: f32) -> [f32; BLOCK_SAMPLES] {
    let mut block = [value; BLOCK_SAMPLES];
    stage.process(&mut block);
    block
}

/// Plus grand écart entre deux échantillons voisins.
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

/// Changement de niveau : fondu enchaîné sur un bloc, sans saut du signal.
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
