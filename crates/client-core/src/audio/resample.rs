//! Rate conversion (F22) by linear interpolation, when the
//! device does not run at 48 kHz. The downmix to mono and the
//! duplication onto the channels happen in the callbacks (see `device`).

/// Rate converter of a continuous mono stream.
#[derive(Debug, Clone)]
pub(crate) struct Resampler {
    /// Input samples per output sample.
    step: f64,
    /// Instant of the next output sample, relative to `previous`
    /// (0 = `previous`, 1 = the next input sample).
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

    /// Converts `input` and appends the result to `output`.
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
        // In irregular chunks, like a device's callbacks.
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
            // One second in, one second out.
            assert!(
                (output.len() as i64 - to as i64).abs() <= 2,
                "{from} → {to}"
            );
            // Same pitch and same level.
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
