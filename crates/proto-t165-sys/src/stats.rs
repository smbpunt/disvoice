//! Percentiles of a series of durations.

use std::time::Duration;

#[derive(Debug, Default, Clone)]
pub struct Samples(Vec<f64>);

impl Samples {
    /// Adds a duration, kept in milliseconds.
    pub fn push(&mut self, duration: Duration) {
        self.0.push(duration.as_secs_f64() * 1000.0);
    }

    pub fn push_value(&mut self, value: f64) {
        self.0.push(value);
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn sum(&self) -> f64 {
        self.0.iter().sum()
    }

    pub fn merge(&mut self, other: &Self) {
        self.0.extend_from_slice(&other.0);
    }

    pub fn at(&self, percent: f64) -> f64 {
        let mut sorted = self.0.clone();
        sorted.sort_by(f64::total_cmp);
        if sorted.is_empty() {
            return f64::NAN;
        }
        let rank = (percent / 100.0 * (sorted.len() - 1) as f64).round() as usize;
        sorted[rank]
    }

    /// Share of the samples above `limit`, in percent.
    pub fn above(&self, limit: f64) -> f64 {
        100.0 * self.0.iter().filter(|v| **v > limit).count() as f64 / self.0.len().max(1) as f64
    }

    pub fn line(&self) -> String {
        format!(
            "n={} p50={:.2} p95={:.2} p99={:.2} max={:.2}",
            self.len(),
            self.at(50.0),
            self.at(95.0),
            self.at(99.0),
            self.at(100.0)
        )
    }
}
