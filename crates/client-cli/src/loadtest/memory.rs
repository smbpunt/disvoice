//! Memory (RSS) of the server under test, sampled throughout the test by a
//! dedicated thread (blocking external commands, outside Tokio).
//!
//! For Docker, a single continuous `docker stats`: under Docker Desktop,
//! each `docker stats --no-stream` freezes the container for a few hundred
//! milliseconds, which would skew the measured losses and delay.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

/// Interval between two `ps` samples.
const PS_PERIOD: Duration = Duration::from_millis(500);

/// Where to read the server memory from.
#[derive(Debug, Clone)]
pub(super) enum MemorySource {
    /// Local process (`ps`).
    Pid(u32),
    /// Docker container (`docker stats`).
    Docker(String),
}

/// Sampling in progress; [`MemoryWatch::finish`] returns the peak.
pub(super) struct MemoryWatch {
    stop: mpsc::Sender<()>,
    child: Option<Child>,
    thread: JoinHandle<Option<u64>>,
}

impl MemoryWatch {
    /// Starts sampling.
    pub(super) fn start(source: &MemorySource) -> std::io::Result<Self> {
        let (stop, stopped) = mpsc::channel();
        match source {
            MemorySource::Pid(pid) => {
                let pid = *pid;
                let thread = std::thread::spawn(move || watch_pid(pid, &stopped));
                Ok(Self {
                    stop,
                    child: None,
                    thread,
                })
            }
            MemorySource::Docker(container) => {
                let mut child = Command::new("docker")
                    .args(["stats", "--format", "{{.MemUsage}}", container])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()?;
                let stdout = child
                    .stdout
                    .take()
                    .ok_or_else(|| std::io::Error::other("docker stats output unavailable"))?;
                let thread = std::thread::spawn(move || watch_lines(BufReader::new(stdout)));
                Ok(Self {
                    stop,
                    child: Some(child),
                    thread,
                })
            }
        }
    }

    /// Stops sampling; returns the peak in KiB. Blocking (waits for the thread).
    pub(super) fn finish(self) -> Option<u64> {
        let _ = self.stop.send(());
        if let Some(mut child) = self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.thread.join().ok().flatten()
    }
}

fn watch_pid(pid: u32, stopped: &mpsc::Receiver<()>) -> Option<u64> {
    let mut peak = None;
    loop {
        let output = Command::new("ps")
            .args(["-o", "rss=", "-p", &pid.to_string()])
            .output();
        if let Ok(output) = output
            && let Some(kib) = parse_ps_rss(&String::from_utf8_lossy(&output.stdout))
        {
            peak = Some(peak.map_or(kib, |peak: u64| peak.max(kib)));
        }
        if !matches!(
            stopped.recv_timeout(PS_PERIOD),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            return peak;
        }
    }
}

fn watch_lines(lines: impl BufRead) -> Option<u64> {
    lines
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| parse_docker_memory(&strip_escapes(&line)))
        .max()
}

/// Strips terminal escape sequences (`ESC [ … letter`).
fn strip_escapes(line: &str) -> String {
    let mut clean = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for skipped in chars.by_ref() {
                if skipped.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            clean.push(c);
        }
    }
    clean
}

/// Output of `ps -o rss=`: an integer in KiB.
fn parse_ps_rss(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// Output of `docker stats`: « 12.5MiB / 7.6GiB »; returns the left part
/// in KiB.
fn parse_docker_memory(text: &str) -> Option<u64> {
    let used = text.split('/').next()?.trim();
    let split = used.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = used.split_at(split);
    let number: f64 = number.trim().parse().ok()?;
    let factor = match unit {
        "B" => 1.0 / 1024.0,
        "KiB" | "kB" | "KB" => 1.0,
        "MiB" | "MB" => 1024.0,
        "GiB" | "GB" => 1024.0 * 1024.0,
        _ => return None,
    };
    Some((number * factor).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_outputs_are_parsed() {
        assert_eq!(parse_ps_rss(" 52344\n"), Some(52344));
        assert_eq!(parse_ps_rss(""), None);
        assert_eq!(parse_docker_memory("12.5MiB / 7.6GiB\n"), Some(12800));
        assert_eq!(parse_docker_memory("1.5GiB / 8GiB"), Some(1_572_864));
        assert_eq!(parse_docker_memory("900KiB / 8GiB"), Some(900));
        assert_eq!(parse_docker_memory("n/a"), None);
    }

    #[test]
    fn streamed_docker_stats_give_the_peak() {
        let stream =
            "\u{1b}[H4.5MiB / 3.8GiB\u{1b}[K\n\u{1b}[K\n\u{1b}[J\u{1b}[H6MiB / 3.8GiB\u{1b}[K\n";
        assert_eq!(watch_lines(stream.as_bytes()), Some(6144));
    }
}
