//! T118 prototype (V1.8): system notifications. Throwaway code: only its
//! measures go into `docs/v1.8/decisions.md`.
//!
//! ```text
//! crates/client/examples/notify_probe/bundle.sh                       # macOS bundle
//! target/notify_probe/NotifyProbe.app/Contents/MacOS/notify_probe     # (a), (b)
//! target/notify_probe/NotifyProbe.app/Contents/MacOS/notify_probe --click 120   # (d)
//! cargo run -p disvoice-client --example notify_probe                 # (c), and Windows
//! cargo run -p disvoice-client --example notify_probe -- --balloon    # Windows fallback
//! ```
//!
//! No input is simulated and no system dialog is answered: the
//! authorization request is sent, its answer waited for at most 60 s, and
//! the state read back. `--click <seconds>` posts one notification and
//! waits that long for a click made by hand.

#[cfg(any(target_os = "macos", windows))]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod sys;

use std::time::Duration;

/// Notifications posted by (b).
#[cfg(any(target_os = "macos", windows))]
const COUNT: usize = 20;
/// Longest wait for the authorization answer, then for each `add`.
#[cfg(any(target_os = "macos", windows))]
const WAIT: Duration = Duration::from_secs(60);

/// Command line options.
#[derive(Debug, Default)]
struct Options {
    /// Seconds to wait for a click on one notification, (d).
    click: Option<u64>,
    /// Windows: the notification area balloon instead of a toast.
    balloon: bool,
}

fn options() -> Options {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--click" => options.click = args.next().and_then(|value| value.parse().ok()),
            "--balloon" => options.balloon = true,
            other => eprintln!("notify_probe: unknown option {other}"),
        }
    }
    options
}

/// p50, p95 and max of durations, in milliseconds.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
fn summary(samples: &[Duration]) -> String {
    if samples.is_empty() {
        return "no sample".to_owned();
    }
    let mut sorted = samples.to_vec();
    sorted.sort();
    let at = |quantile: f64| {
        let index = ((sorted.len() as f64 * quantile).ceil() as usize).clamp(1, sorted.len()) - 1;
        sorted[index].as_secs_f64() * 1000.0
    };
    format!(
        "p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms ({} samples)",
        at(0.5),
        at(0.95),
        at(1.0),
        sorted.len()
    )
}

fn main() {
    let options = options();
    #[cfg(any(target_os = "macos", windows))]
    sys::run(&options);
    #[cfg(not(any(target_os = "macos", windows)))]
    eprintln!("notify_probe: macOS and Windows only ({options:?})");
}
