//! Processor time and turns of a task.

use std::time::{Duration, Instant};

use rustix::time::{ClockId, clock_gettime};

use crate::signal::TaskStats;

/// Counters of a task. The work of a turn never awaits, so the time of the
/// thread between its start and its end is that of the task.
#[derive(Debug, Default)]
pub(super) struct Meter {
    pub(super) stats: TaskStats,
    waits_us: Vec<u32>,
}

/// Start of a turn: wall clock and processor time.
pub(super) struct Turn(Instant, u64);

fn cpu_us(clock: ClockId) -> u64 {
    let time = clock_gettime(clock);
    time.tv_sec as u64 * 1_000_000 + time.tv_nsec as u64 / 1000
}

impl Meter {
    pub(super) fn start(&self) -> Turn {
        Turn(Instant::now(), cpu_us(ClockId::ThreadCPUTime))
    }

    pub(super) fn end(&mut self, turn: Turn) {
        self.stats.busy_us += cpu_us(ClockId::ThreadCPUTime).saturating_sub(turn.1);
        let wall = turn.0.elapsed().as_micros() as u64;
        self.stats.longest_us = self.stats.longest_us.max(wall);
    }

    /// Time a datagram spent between the receive loop and the task.
    pub(super) fn waited(&mut self, wait: Duration) {
        self.waits_us.push(wait.as_micros() as u32);
    }

    /// Counters since the last call.
    pub(super) fn take(&mut self) -> TaskStats {
        let mut stats = std::mem::take(&mut self.stats);
        self.waits_us.sort_unstable();
        if let Some(last) = self.waits_us.last() {
            stats.wait_max_us = u64::from(*last);
            stats.wait_p95_us = u64::from(self.waits_us[self.waits_us.len() * 95 / 100]);
        }
        self.waits_us.clear();
        stats
    }
}

/// Processor time of the process.
pub(super) fn process_cpu_us() -> u64 {
    cpu_us(ClockId::ProcessCPUTime)
}

/// Resident memory of the process, through `ps` or `/proc`.
pub(super) fn rss_kib() -> u64 {
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        let line = status.lines().find(|line| line.starts_with("VmRSS:"));
        return line
            .and_then(|line| line.split_whitespace().nth(1)?.parse().ok())
            .unwrap_or(0);
    }
    std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok()?.trim().parse().ok())
        .unwrap_or(0)
}
