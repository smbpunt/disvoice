//! Throwaway prototypes of T165 (V1.12). Never merged.

pub mod reduce;
pub mod synth;
pub mod view;

use std::time::{Duration, Instant};

/// Waits for `deadline`: sleeps, then spins over the last half millisecond.
pub fn wait_until(deadline: Instant) {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        if left > Duration::from_micros(700) {
            std::thread::sleep(left - Duration::from_micros(500));
        } else {
            std::hint::spin_loop();
        }
    }
}
