//! Processor time of the server under test, read by `ps` at both ends of the
//! measurement (local process only).

use std::process::Command;
use std::time::{Duration, Instant};

use super::memory::MemorySource;

/// Processor time used by a process, at an instant.
#[derive(Debug, Clone, Copy)]
pub(super) struct CpuReading {
    at: Instant,
    used: Duration,
}

impl CpuReading {
    /// Reads it now; `None` for a container or if `ps` does not answer.
    /// Blocking.
    pub(super) fn now(source: &MemorySource) -> Option<Self> {
        let MemorySource::Pid(pid) = source else {
            return None;
        };
        let output = Command::new("ps")
            .args(["-o", "time=", "-p", &pid.to_string()])
            .output()
            .ok()?;
        let used = parse_ps_time(&String::from_utf8_lossy(&output.stdout))?;
        Some(Self {
            at: Instant::now(),
            used,
        })
    }

    /// Part of one core used since `self`, in percent.
    pub(super) fn percent_until(&self, end: &Self) -> f64 {
        let used = end.used.saturating_sub(self.used).as_secs_f64();
        let elapsed = end.at.saturating_duration_since(self.at).as_secs_f64();
        used * 100.0 / elapsed.max(0.001)
    }
}

/// Output of `ps -o time=`: « 1:02.50 » on macOS, « 01:02:03 » or
/// « 1-02:03:04 » on Linux.
fn parse_ps_time(text: &str) -> Option<Duration> {
    let text = text.trim();
    let (days, clock) = match text.split_once('-') {
        Some((days, clock)) => (days.parse::<f64>().ok()?, clock),
        None => (0.0, text),
    };
    let seconds = clock.split(':').try_fold(0.0, |total, field| {
        field.parse::<f64>().ok().map(|value| total * 60.0 + value)
    })?;
    Duration::try_from_secs_f64(days * 86_400.0 + seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_times_are_parsed() {
        let parsed = |text| parse_ps_time(text).map(|time| time.as_secs_f64());
        assert_eq!(parsed("  1:02.50\n"), Some(62.5));
        assert_eq!(parsed("01:02:03"), Some(3_723.0));
        assert_eq!(parsed("1-00:00:04"), Some(86_404.0));
        assert_eq!(parsed(""), None);
        assert_eq!(parsed("n/a"), None);
    }

    #[test]
    fn two_cores_used_make_two_hundred_percent() {
        let at = Instant::now();
        let start = CpuReading {
            at,
            used: Duration::from_secs(1),
        };
        let end = CpuReading {
            at: at + Duration::from_secs(10),
            used: Duration::from_secs(21),
        };
        assert!((start.percent_until(&end) - 200.0).abs() < 1e-9);
    }
}
