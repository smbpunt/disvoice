//! Gain du micro (F23), premier étage de la chaîne d'émission.

use super::settings::MicGain;

/// Applique le gain à un bloc, en écrêtant à la pleine échelle.
pub(crate) fn apply_gain(block: &mut [f32], gain: MicGain) {
    let factor = gain.factor();
    if factor == 1.0 {
        return;
    }
    for sample in block.iter_mut() {
        *sample = (*sample * factor).clamp(-1.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rms, sine};

    #[test]
    fn gain_scales_the_signal_and_clips_at_full_scale() {
        let input = sine(440.0, 0.1, 480);
        let mut louder = input.clone();
        apply_gain(&mut louder, MicGain::from_db(6.0).unwrap());
        assert!((rms(&louder) / rms(&input) - 1.995).abs() < 0.01);

        let mut quieter = input.clone();
        apply_gain(&mut quieter, MicGain::from_db(-20.0).unwrap());
        assert!((rms(&quieter) / rms(&input) - 0.1).abs() < 0.001);

        let mut unchanged = input.clone();
        apply_gain(&mut unchanged, MicGain::default());
        assert_eq!(unchanged, input);

        let mut clipped = sine(440.0, 0.9, 480);
        apply_gain(&mut clipped, MicGain::from_db(20.0).unwrap());
        assert!(clipped.iter().all(|sample| sample.abs() <= 1.0));
    }
}
