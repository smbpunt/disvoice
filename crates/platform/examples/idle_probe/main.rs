//! T99 prototype (throwaway, `proto/v1.7` branch): system-wide idle time,
//! session lock and display sleep, read by polling.
//!
//! Run: `cargo run -p disvoice-platform --example idle_probe --release`.
//!
//! (a) idle seconds read every second for 120 s, with the gaps counted (a
//!     reading either rises by the time elapsed since the previous one, or
//!     falls back near 0 after an input); (b) cost of 10 000 idle reads;
//!     (c) session lock and display sleep, with the cost of 10 000 reads.
//!
//! The probe never locks the screen, never sleeps the display, never
//! simulates input and never asks for a system permission.

// Only the macOS and Windows probes use the shared code.
#![cfg_attr(
    not(any(target_os = "macos", windows)),
    allow(dead_code, unused_imports)
)]

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod win;

use std::time::{Duration, Instant};

/// Number of one-second idle readings in (a).
const READINGS: usize = 120;
/// Number of reads timed in (b) and (c).
const TIMED_READS: usize = 10_000;
/// Tolerance on "rises by the elapsed time" and "falls back near 0", seconds.
const TOLERANCE_S: f64 = 0.25;

/// A state read timed in (c): its label and the read itself.
type TimedRead = (&'static str, fn() -> bool);

/// What the probe needs from one system.
trait Probe {
    /// System name, for the log.
    fn name(&self) -> &'static str;
    /// Notes logged before the readings (permission state…).
    fn preamble(&self) -> Vec<String>;
    /// Seconds since the last input event of the whole session.
    fn idle_seconds(&self) -> Option<f64>;
    /// Session state, one `name=value` line per field read.
    fn session_state(&self) -> Vec<String>;
    /// Timed lock/display reads for (c): label and the function to time.
    fn timed_state_reads(&self) -> Vec<TimedRead>;
}

fn main() {
    #[cfg(target_os = "macos")]
    run(&macos::MacProbe);
    #[cfg(windows)]
    run(&win::WindowsProbe);
    #[cfg(not(any(target_os = "macos", windows)))]
    println!("idle_probe: macOS and Windows only");
}

#[cfg(any(target_os = "macos", windows))]
fn run(probe: &dyn Probe) {
    println!("== idle_probe ({}) ==", probe.name());
    for line in probe.preamble() {
        println!("{line}");
    }
    println!("-- (c) session state at start --");
    for line in probe.session_state() {
        println!("{line}");
    }
    idle_readings(probe);
    println!("-- (b) cost of {TIMED_READS} idle reads --");
    let idle = time_reads(|| probe.idle_seconds().is_some());
    print_costs("idle_seconds", &idle);
    println!("-- (c) cost of {TIMED_READS} state reads --");
    for (label, read) in probe.timed_state_reads() {
        let costs = time_reads(read);
        print_costs(label, &costs);
    }
    println!("-- (c) session state at end --");
    for line in probe.session_state() {
        println!("{line}");
    }
}

/// (a): one reading per second, each compared with the previous one.
#[cfg(any(target_os = "macos", windows))]
fn idle_readings(probe: &dyn Probe) {
    println!("-- (a) {READINGS} readings, one per second --");
    println!("i\tt_s\tidle_s\tdelta_s\tverdict");
    let start = Instant::now();
    let mut previous: Option<(Instant, f64)> = None;
    let mut gaps = 0usize;
    let mut unreadable = 0usize;
    let mut resets = 0usize;
    let mut values = Vec::with_capacity(READINGS);
    for i in 0..READINGS {
        let due = start + Duration::from_secs(i as u64);
        if let Some(wait) = due.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        let now = Instant::now();
        let Some(idle) = probe.idle_seconds() else {
            unreadable += 1;
            println!(
                "{i}\t{:.3}\t-\t-\tUNREADABLE",
                now.duration_since(start).as_secs_f64()
            );
            continue;
        };
        values.push(idle);
        let (delta, verdict) = match previous {
            None => (f64::NAN, "first"),
            Some((at, before)) => {
                let elapsed = now.duration_since(at).as_secs_f64();
                let delta = idle - before;
                if (delta - elapsed).abs() <= TOLERANCE_S {
                    (delta, "rise")
                } else if idle <= elapsed + TOLERANCE_S {
                    resets += 1;
                    (delta, "reset")
                } else {
                    gaps += 1;
                    (delta, "GAP")
                }
            }
        };
        println!(
            "{i}\t{:.3}\t{idle:.3}\t{delta:.3}\t{verdict}",
            now.duration_since(start).as_secs_f64()
        );
        previous = Some((now, idle));
    }
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    println!(
        "summary (a): readings={} unreadable={unreadable} gaps={gaps} resets={resets} \
         min={min:.3}s max={max:.3}s",
        values.len()
    );
}

/// Times each of `TIMED_READS` calls separately, sorted ascending.
#[cfg(any(target_os = "macos", windows))]
fn time_reads(read: impl Fn() -> bool) -> Vec<Duration> {
    let mut costs = Vec::with_capacity(TIMED_READS);
    let mut failures = 0usize;
    for _ in 0..TIMED_READS {
        let start = Instant::now();
        let ok = std::hint::black_box(read());
        costs.push(start.elapsed());
        if !ok {
            failures += 1;
        }
    }
    if failures > 0 {
        println!("  ({failures} reads returned nothing)");
    }
    costs.sort_unstable();
    costs
}

#[cfg(any(target_os = "macos", windows))]
fn print_costs(label: &str, sorted: &[Duration]) {
    let at = |q: f64| sorted[((sorted.len() - 1) as f64 * q).round() as usize];
    println!(
        "{label}: n={} p50={:?} p99={:?} max={:?}",
        sorted.len(),
        at(0.50),
        at(0.99),
        at(1.0)
    );
}
