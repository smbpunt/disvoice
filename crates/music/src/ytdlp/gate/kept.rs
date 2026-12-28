//! The refusal of YouTube on the disk (F564): a restart neither shortens the
//! wait, nor forgets that the next refusal is a longer one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::rule::LONGEST_WAIT;
use crate::key::write_private;

/// Name of the file in the data folder. It holds the end of the wait, in
/// milliseconds since 1970, and is there until YouTube answers.
const FILE: &str = "youtube-refused";

/// Time of the day, which alone means something after a restart.
pub trait WallClock: Send + Sync + 'static {
    /// Now.
    fn now(&self) -> SystemTime;
}

/// Clock of the machine.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl WallClock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// The file.
#[derive(Clone)]
pub(super) struct Kept {
    folder: PathBuf,
}

impl Kept {
    pub(super) fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
        }
    }

    /// What is left to wait, zero once it is over; `None`: no refusal. Never
    /// more than the longest wait, whatever became of the clock. Blocks.
    pub(super) fn read(&self, now: SystemTime) -> Option<Duration> {
        let text = match fs::read_to_string(self.folder.join(FILE)) {
            Ok(text) => text,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    tracing::warn!("{FILE} not read, no wait for YouTube: {error}");
                }
                return None;
            }
        };
        let Ok(until) = text.trim().parse() else {
            tracing::warn!("{FILE} is damaged, no wait for YouTube");
            return None;
        };
        let since = now.duration_since(UNIX_EPOCH).unwrap_or_default();
        let left = Duration::from_millis(until).saturating_sub(since);
        Some(left.min(LONGEST_WAIT))
    }

    /// Keeps the end of a wait, or removes it. Blocks.
    pub(super) fn write(&self, until: Option<SystemTime>) -> io::Result<()> {
        let path = self.folder.join(FILE);
        let Some(until) = until else {
            return match fs::remove_file(&path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                Ok(()) | Err(_) => Ok(()),
            };
        };
        let since = until.duration_since(UNIX_EPOCH).unwrap_or_default();
        write_private(&self.folder, &path, &since.as_millis().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    /// F564: found again at the next start, shorter by the time spent
    /// stopped; 30 minutes at most, even if the clock went back.
    #[test]
    fn a_wait_is_read_again() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Kept::new(folder.path());
        let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        assert_eq!(kept.read(now), None);
        kept.write(Some(now + 10 * MINUTE)).unwrap();
        for (at, left) in [
            (now, 10 * MINUTE),
            (now + 4 * MINUTE, 6 * MINUTE),
            (now + 600 * MINUTE, Duration::ZERO),
            (now - 600 * MINUTE, 30 * MINUTE),
            (UNIX_EPOCH, 30 * MINUTE),
        ] {
            assert_eq!(kept.read(at), Some(left));
        }
        kept.write(None).unwrap();
        assert_eq!(kept.read(now), None);
        // Nothing to remove any more.
        kept.write(None).unwrap();
    }

    #[test]
    fn a_damaged_file_keeps_nobody_waiting() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Kept::new(folder.path());
        for damaged in [&b""[..], b"soon", b"-1", b"1e9", b"\xff\xfe"] {
            fs::write(folder.path().join(FILE), damaged).unwrap();
            assert_eq!(kept.read(SystemTime::now()), None, "{damaged:?}");
        }
        let largest = u64::MAX.to_string();
        fs::write(folder.path().join(FILE), largest).unwrap();
        assert_eq!(kept.read(SystemTime::now()), Some(LONGEST_WAIT));
    }
}
