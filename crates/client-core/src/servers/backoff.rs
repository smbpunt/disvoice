//! Wait before a new attempt (F08): exponential, bounded, with
//! jitter so that clients cut off together do not all come back at
//! the same millisecond. Pure logic; the randomness is injected.

use std::time::Duration;

/// Source of randomness for the jitter.
pub trait Jitter: Send + Sync {
    /// Uniform number in [0, 1).
    fn sample(&self) -> f64;
}

/// Jitter drawn from the system generator.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemJitter;

impl Jitter for SystemJitter {
    fn sample(&self) -> f64 {
        let mut bytes = [0u8; 4];
        // Without randomness, the maximum jitter remains a valid wait.
        if getrandom::fill(&mut bytes).is_err() {
            return 0.0;
        }
        f64::from(u32::from_le_bytes(bytes)) / (f64::from(u32::MAX) + 1.0)
    }
}

/// Bounds of the wait between two attempts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    /// Wait before the first try after a cut (before jitter).
    pub initial: Duration,
    /// Attente maximale (avant gigue).
    pub max: Duration,
}

impl Default for ReconnectPolicy {
    /// 500 ms, doubled at each failure, up to 30 s.
    fn default() -> Self {
        Self {
            initial: Duration::from_millis(500),
            max: Duration::from_secs(30),
        }
    }
}

impl ReconnectPolicy {
    /// Wait before try number `attempt` (1 for the first):
    /// `initial × 2^(attempt−1)`, bounded by `max`, then reduced by at most
    /// half according to `jitter` (in [0, 1)), never below `at_least`.
    pub fn delay(&self, attempt: u32, jitter: f64, at_least: Duration) -> Duration {
        let doublings = attempt.saturating_sub(1).min(31);
        let full = self.initial.saturating_mul(1u32 << doublings).min(self.max);
        let jitter = jitter.clamp(0.0, 1.0);
        let delay = full.mul_f64(0.5 + jitter / 2.0).min(full);
        delay.max(at_least)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> ReconnectPolicy {
        ReconnectPolicy {
            initial: Duration::from_millis(100),
            max: Duration::from_secs(1),
        }
    }

    #[test]
    fn delay_doubles_then_saturates() {
        let full = |attempt| policy().delay(attempt, 1.0, Duration::ZERO);
        assert_eq!(full(1), Duration::from_millis(100));
        assert_eq!(full(2), Duration::from_millis(200));
        assert_eq!(full(4), Duration::from_millis(800));
        assert_eq!(full(5), Duration::from_secs(1));
        assert_eq!(full(u32::MAX), Duration::from_secs(1));
    }

    #[test]
    fn jitter_halves_at_most() {
        let policy = policy();
        assert_eq!(
            policy.delay(2, 0.0, Duration::ZERO),
            Duration::from_millis(100)
        );
        assert_eq!(
            policy.delay(2, 0.5, Duration::ZERO),
            Duration::from_millis(150)
        );
        assert!(policy.delay(2, 0.999, Duration::ZERO) <= Duration::from_millis(200));
    }

    #[test]
    fn server_delay_is_a_floor() {
        let at_least = Duration::from_secs(60);
        assert_eq!(policy().delay(1, 0.0, at_least), at_least);
    }

    #[test]
    fn system_jitter_stays_in_range() {
        for _ in 0..1000 {
            let sample = SystemJitter.sample();
            assert!((0.0..1.0).contains(&sample));
        }
    }
}
