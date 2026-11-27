//! Changement de fréquence (F22) par interpolation linéaire, quand le
//! périphérique ne tourne pas à 48 kHz. Le passage en mono et la
//! duplication sur les canaux se font dans les rappels (voir `device`).

/// Convertisseur de fréquence d'un flux mono continu.
#[derive(Debug, Clone)]
pub(crate) struct Resampler {
    /// Échantillons d'entrée par échantillon de sortie.
    step: f64,
    /// Instant du prochain échantillon de sortie, relatif à `previous`
    /// (0 = `previous`, 1 = l'échantillon d'entrée suivant).
    position: f64,
    previous: f32,
}

impl Resampler {
    pub(crate) fn new(from_rate: u32, to_rate: u32) -> Self {
        Self {
            step: f64::from(from_rate) / f64::from(to_rate.max(1)),
            position: 0.0,
            previous: 0.0,
        }
    }

    /// Convertit `input` et ajoute le résultat à `output`.
    pub(crate) fn process(&mut self, input: &[f32], output: &mut Vec<f32>) {
        if self.step == 1.0 {
            output.extend_from_slice(input);
            return;
        }
        for &sample in input {
            while self.position < 1.0 {
                let weight = self.position as f32;
                output.push(self.previous + (sample - self.previous) * weight);
                self.position += self.step;
            }
            self.position -= 1.0;
            self.previous = sample;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{rising_zero_crossings, rms, sine_at};

    fn convert(from: u32, to: u32, frequency: f32) -> (Vec<f32>, Vec<f32>) {
        let input = sine_at(frequency, 0.5, from as usize, from);
        let mut resampler = Resampler::new(from, to);
        let mut output = Vec::new();
        // Par morceaux irréguliers, comme les rappels d'un périphérique.
        for chunk in input.chunks(441) {
            resampler.process(chunk, &mut output);
        }
        (input, output)
    }

    #[test]
    fn rates_are_converted_to_and_from_48_khz() {
        for (from, to) in [
            (44_100, 48_000),
            (48_000, 44_100),
            (16_000, 48_000),
            (96_000, 48_000),
        ] {
            let (input, output) = convert(from, to, 440.0);
            // Une seconde en entrée, une seconde en sortie.
            assert!(
                (output.len() as i64 - to as i64).abs() <= 2,
                "{from} → {to}"
            );
            // Même hauteur et même niveau.
            let crossings = rising_zero_crossings(&output) as i64;
            assert!((crossings - 440).abs() <= 1, "{from} → {to} : {crossings}");
            assert!((rms(&output) / rms(&input) - 1.0).abs() < 0.02);
        }
    }

    #[test]
    fn same_rate_is_untouched() {
        let (input, output) = convert(48_000, 48_000, 1000.0);
        assert_eq!(input, output);
    }
}
