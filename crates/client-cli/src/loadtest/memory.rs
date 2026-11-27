//! Mémoire du serveur sous test (RSS), relevée pendant tout le test par un
//! fil d'exécution dédié (commandes externes bloquantes, hors de Tokio).
//!
//! Pour Docker, un seul `docker stats` en continu : sous Docker Desktop,
//! chaque `docker stats --no-stream` gèle le conteneur quelques centaines
//! de millisecondes, ce qui fausserait les pertes et le délai mesurés.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

/// Intervalle entre deux relevés `ps`.
const PS_PERIOD: Duration = Duration::from_millis(500);

/// D'où lire la mémoire du serveur.
#[derive(Debug, Clone)]
pub(super) enum MemorySource {
    /// Processus local (`ps`).
    Pid(u32),
    /// Conteneur Docker (`docker stats`).
    Docker(String),
}

/// Relevé en cours ; [`MemoryWatch::finish`] rend le pic.
pub(super) struct MemoryWatch {
    stop: mpsc::Sender<()>,
    child: Option<Child>,
    thread: JoinHandle<Option<u64>>,
}

impl MemoryWatch {
    /// Commence les relevés.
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
                    .ok_or_else(|| std::io::Error::other("sortie de docker stats indisponible"))?;
                let thread = std::thread::spawn(move || watch_lines(BufReader::new(stdout)));
                Ok(Self {
                    stop,
                    child: Some(child),
                    thread,
                })
            }
        }
    }

    /// Arrête les relevés ; rend le pic en Kio. Bloquant (attend le fil).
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

/// Retire les séquences d'échappement du terminal (`ESC [ … lettre`).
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

/// Sortie de `ps -o rss=` : un entier en Kio.
fn parse_ps_rss(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// Sortie de `docker stats` : « 12.5MiB / 7.6GiB » ; rend la partie
/// gauche en Kio.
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
