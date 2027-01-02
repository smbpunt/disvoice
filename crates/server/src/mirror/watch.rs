//! Watching of the file by polling: size and date first, then
//! content fingerprint. A content is returned only after two identical
//! reads (a half-written file deletes nothing), and never
//! when it is the server's own write. An edit that changes neither the size nor
//! the date, which some file systems count in seconds, is seen too: a content is
//! read again at the poll that follows. Without a crate: reliable on a Docker
//! volume and with editors that replace the file.

use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::SystemTime;

use sha2::{Digest, Sha256};

use super::write::read_optional;

/// SHA-256 fingerprint of a content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fingerprint([u8; 32]);

impl Fingerprint {
    fn of(text: &str) -> Self {
        Self(Sha256::digest(text.as_bytes()).into())
    }
}

/// What the disk shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// No file.
    Missing,
    /// A content.
    Content(Fingerprint),
}

/// Size and modification date, read without opening the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Probe {
    Missing,
    Present { len: u64, modified: SystemTime },
}

/// What a poll found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    /// Nothing new, or a content not yet stable.
    Quiet,
    /// New content, identical over two reads.
    Changed(String),
    /// The file disappeared, over two reads.
    Missing,
}

/// Rule of the two identical reads.
#[derive(Debug, Default)]
struct Stability {
    accepted: Option<Seen>,
    candidate: Option<Seen>,
}

impl Stability {
    /// True if `seen` is new and seen for the second time in a row.
    fn observe(&mut self, seen: Seen) -> bool {
        if self.accepted == Some(seen) {
            self.candidate = None;
            return false;
        }
        if self.candidate == Some(seen) {
            self.accepted = Some(seen);
            self.candidate = None;
            return true;
        }
        self.candidate = Some(seen);
        false
    }

    /// `seen` is known: it will not be returned.
    fn accept(&mut self, seen: Seen) {
        self.accepted = Some(seen);
        self.candidate = None;
    }

    /// No content waiting for a second read.
    fn settled(&self) -> bool {
        self.candidate.is_none()
    }
}

/// Watching of a file.
#[derive(Debug)]
pub(crate) struct Watcher {
    path: PathBuf,
    probe: Option<Probe>,
    /// The content was read again at a later poll than the one that found this
    /// probe: from then on, an edit has another date.
    probe_is_old: bool,
    stability: Stability,
}

impl Watcher {
    /// Watches `path`, whose content `known` is already handled; `None`: its
    /// absence is.
    pub(crate) fn new(path: PathBuf, known: Option<&str>) -> Self {
        let mut stability = Stability::default();
        stability.accept(known.map_or(Seen::Missing, |text| Seen::Content(Fingerprint::of(text))));
        Self {
            path,
            probe: None,
            probe_is_old: false,
            stability,
        }
    }

    /// The server just wrote `text`: this content will not be returned.
    pub(crate) fn accept_own(&mut self, text: &str) {
        self.stability.accept(Seen::Content(Fingerprint::of(text)));
        self.probe = None;
    }

    /// One poll, outside Tokio tasks. A `JoinError`
    /// (runtime stopped) does not return the watching.
    pub(crate) async fn poll(
        mut self,
    ) -> Result<(Self, std::io::Result<Event>), tokio::task::JoinError> {
        tokio::task::spawn_blocking(move || {
            let event = self.poll_blocking();
            (self, event)
        })
        .await
    }

    fn poll_blocking(&mut self) -> std::io::Result<Event> {
        let probe = probe(&self.path)?;
        let same = self.probe == Some(probe);
        if same && self.probe_is_old && self.stability.settled() {
            return Ok(Event::Quiet);
        }
        let text = match probe {
            Probe::Missing => None,
            Probe::Present { .. } => read_optional(&self.path)?,
        };
        // Once read only: a file that could not be is tried again, its date not
        // moving when it is opened to the server.
        self.probe_is_old = same;
        self.probe = Some(probe);
        let seen = text
            .as_deref()
            .map_or(Seen::Missing, |text| Seen::Content(Fingerprint::of(text)));
        if !self.stability.observe(seen) {
            return Ok(Event::Quiet);
        }
        Ok(text.map_or(Event::Missing, Event::Changed))
    }
}

fn probe(path: &std::path::Path) -> std::io::Result<Probe> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(Probe::Present {
            len: metadata.len(),
            modified: metadata.modified()?,
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Probe::Missing),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(text: &str) -> Seen {
        Seen::Content(Fingerprint::of(text))
    }

    #[test]
    fn a_content_is_reported_after_two_identical_reads_only() {
        let mut stability = Stability::default();
        stability.accept(content("a"));
        assert!(!stability.observe(content("a")));
        assert!(!stability.observe(content("ab")), "half written");
        assert!(!stability.observe(content("abc")), "still in progress");
        assert!(stability.observe(content("abc")), "stable");
        assert!(!stability.observe(content("abc")), "already returned");
    }

    #[test]
    fn the_servers_own_write_is_not_reported() {
        let mut stability = Stability::default();
        stability.accept(content("écrit par le serveur"));
        assert!(!stability.observe(content("écrit par le serveur")));
        assert!(!stability.observe(content("écrit par le serveur")));
        assert!(stability.settled());
    }

    #[test]
    fn a_missing_file_is_reported_after_two_reads() {
        let mut stability = Stability::default();
        stability.accept(content("a"));
        assert!(!stability.observe(Seen::Missing), "editor that replaces");
        assert!(!stability.observe(content("a")));
        assert!(!stability.observe(Seen::Missing));
        assert!(stability.observe(Seen::Missing));
    }

    #[test]
    fn the_watcher_reads_a_real_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        std::fs::write(&path, "a").unwrap();
        let mut watcher = Watcher::new(path.clone(), Some("a"));
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        std::fs::write(&path, "b").unwrap();
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Changed("b".into()));
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        watcher.accept_own("c");
        std::fs::write(&path, "c").unwrap();
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Missing);
    }

    /// Writes a content of the same size, without the date of the file moving:
    /// the clock of the file system did not advance since the last write.
    fn write_at_the_same_date(path: &std::path::Path, text: &str) {
        let before = std::fs::metadata(path).unwrap();
        assert_eq!(before.len(), text.len() as u64);
        std::fs::write(path, text).unwrap();
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(before.modified().unwrap()).unwrap();
        drop(file);
        assert_eq!(
            probe(path).unwrap(),
            Probe::Present {
                len: before.len(),
                modified: before.modified().unwrap(),
            }
        );
    }

    /// The server has just written the file and read it again when the admin
    /// writes there.
    #[test]
    fn an_edit_of_the_same_size_at_the_same_date_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        std::fs::write(&path, "a").unwrap();
        let mut watcher = Watcher::new(path.clone(), None);
        watcher.accept_own("a");
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        write_at_the_same_date(&path, "b");
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Changed("b".into()));
    }

    /// Saved closed to the server, then opened to it: its date does not move.
    #[cfg(unix)]
    #[test]
    fn a_file_that_could_not_be_read_is_tried_again() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        std::fs::write(&path, "b").unwrap();
        let mode = |mode| std::fs::set_permissions(&path, PermissionsExt::from_mode(mode)).unwrap();
        mode(0);
        if std::fs::read(&path).is_ok() {
            eprintln!("skipped: root reads everything");
            return;
        }
        let mut watcher = Watcher::new(path.clone(), Some("a"));
        for _ in 0..3 {
            assert!(watcher.poll_blocking().is_err());
        }
        mode(0o600);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Changed("b".into()));
    }

    /// Only its size and its date are: an edit that changes neither, later than
    /// any real one could, goes unseen.
    #[test]
    fn a_file_at_rest_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        std::fs::write(&path, "a").unwrap();
        let mut watcher = Watcher::new(path.clone(), Some("a"));
        for _ in 0..2 {
            assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        }
        write_at_the_same_date(&path, "b");
        for _ in 0..3 {
            assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        }
    }

    #[test]
    fn a_known_absence_is_not_reported() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disvoice.toml");
        let mut watcher = Watcher::new(path.clone(), None);
        for _ in 0..3 {
            assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        }
        std::fs::write(&path, "a").unwrap();
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Quiet);
        assert_eq!(watcher.poll_blocking().unwrap(), Event::Changed("a".into()));
    }
}
