//! Microphone level (F20): RMS value of a block, in dBFS.

use super::settings::VoiceThreshold;

/// Does the interface show the microphone level (F20)? Hidden, it need not be
/// measured when nothing else uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LevelDisplay {
    Shown,
    Hidden,
}

/// Level of a signal in dBFS (0 = full scale), floor at -100.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Level(f32);

impl Level {
    /// Digital silence.
    pub const SILENCE: Self = Self(-100.0);

    /// RMS level of a block of samples in [-1, 1].
    pub(crate) fn of(samples: &[f32]) -> Self {
        if samples.is_empty() {
            return Self::SILENCE;
        }
        let energy: f32 = samples.iter().map(|sample| sample * sample).sum();
        let rms = (energy / samples.len() as f32).sqrt();
        if rms <= 0.0 {
            return Self::SILENCE;
        }
        Self((20.0 * rms.log10()).max(Self::SILENCE.0))
    }

    /// Valeur en dBFS.
    pub fn dbfs(self) -> f32 {
        self.0
    }

    /// Does the level exceed the voice activation threshold?
    pub fn exceeds(self, threshold: VoiceThreshold) -> bool {
        self.0 >= threshold.dbfs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::{sine, white_noise};

    #[test]
    fn level_follows_the_signal_energy() {
        assert_eq!(Level::of(&[0.0; 480]), Level::SILENCE);
        assert_eq!(Level::of(&[]), Level::SILENCE);
        // Full-scale sine: -3 dBFS.
        let full = Level::of(&sine(1000.0, 1.0, 480));
        assert!((full.dbfs() + 3.01).abs() < 0.1, "{full:?}");
        // Dix fois plus faible : 20 dB de moins.
        let quiet = Level::of(&sine(1000.0, 0.1, 480));
        assert!((quiet.dbfs() + 23.01).abs() < 0.1, "{quiet:?}");
        let noise = Level::of(&white_noise(0.01, 480, 1));
        assert!(noise < quiet);
        let threshold = VoiceThreshold::from_dbfs(-30.0).unwrap();
        assert!(quiet.exceeds(threshold));
        assert!(!noise.exceeds(threshold));
    }
}
