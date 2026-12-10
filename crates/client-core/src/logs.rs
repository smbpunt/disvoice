//! Client log file, in its data folder. At
//! launch, a file that has grown too big is set aside (it replaces the
//! previous one): at most two files, no endless growth. The client
//! reads its end back for the logs view (F64) and attaches them to the
//! debug export (F148).

use std::fs::{File, OpenOptions};
#[cfg(any(feature = "share", test))]
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

/// Name of the log file in the client folder.
pub const LOG_FILE: &str = "disvoice.log";

/// Name of the file set aside at launch.
const PREVIOUS_LOG_FILE: &str = "disvoice.log.1";

/// Size beyond which the file is set aside at launch.
const MAX_LOG_SIZE: u64 = 5 * 1024 * 1024;

/// Path of the log file in the client folder `dir`.
pub fn log_file(dir: &Path) -> PathBuf {
    dir.join(LOG_FILE)
}

/// Client log files that exist in `dir`, the previous one
/// first, for the debug export (F148). Blocking call.
#[cfg(feature = "share")]
pub(crate) fn log_files(dir: &Path) -> Vec<PathBuf> {
    [PREVIOUS_LOG_FILE, LOG_FILE]
        .into_iter()
        .map(|name| dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

/// Should a file of this size be set aside at launch?
fn needs_rotation(size: u64) -> bool {
    size > MAX_LOG_SIZE
}

/// Opens the log file for appending, after creating the folder and
/// setting aside a file that is too big. Blocking call, to make at launch.
pub fn open_log_file(dir: &Path) -> std::io::Result<File> {
    std::fs::create_dir_all(dir)?;
    let path = log_file(dir);
    let size = std::fs::metadata(&path).map_or(0, |metadata| metadata.len());
    if needs_rotation(size) {
        std::fs::rename(&path, dir.join(PREVIOUS_LOG_FILE))?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

/// At most this many bytes read on each read: the end of the file is enough for
/// the last lines shown.
#[cfg(any(feature = "share", test))]
const TAIL_BYTES: u64 = 128 * 1024;

/// Reading the end of the log file, line by line, as it
/// fills up (F64). Held by the engine while the tab is
/// open, used outside async tasks.
#[cfg(any(feature = "share", test))]
#[derive(Debug)]
pub(crate) struct LogTail {
    path: PathBuf,
    /// Position read so far; `None` before the first read.
    offset: Option<u64>,
    /// Start of the last line, not finished yet.
    partial: Vec<u8>,
}

#[cfg(any(feature = "share", test))]
impl LogTail {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: None,
            partial: Vec::new(),
        }
    }

    /// Complete lines added since the previous read; the first
    /// starts from the end of the file. A shortened file (reset
    /// at launch) is read again from the start. Blocking call.
    pub(crate) fn read_new(&mut self) -> std::io::Result<Vec<String>> {
        let mut file = File::open(&self.path)?;
        let len = file.metadata()?.len();
        let from = match self.offset {
            Some(offset) if offset <= len => offset,
            Some(_) | None => {
                self.partial.clear();
                0
            }
        };
        let start = from.max(len.saturating_sub(TAIL_BYTES));
        // A read that does not start at a known line start: the first
        // line, cut off, is discarded.
        let skip_first = start > 0 && (start != from || self.offset.is_none());
        if start != from {
            self.partial.clear();
        }
        file.seek(SeekFrom::Start(start))?;
        let mut bytes = std::mem::take(&mut self.partial);
        file.take(len - start).read_to_end(&mut bytes)?;
        self.offset = Some(len);
        Ok(self.split_lines(bytes, skip_first))
    }

    /// Finished lines of `bytes`; the end without a line break is
    /// kept for the next read.
    fn split_lines(&mut self, bytes: Vec<u8>, skip_first: bool) -> Vec<String> {
        let mut pieces: Vec<&[u8]> = bytes.split(|byte| *byte == b'\n').collect();
        self.partial = pieces.pop().map(<[u8]>::to_vec).unwrap_or_default();
        let skip = usize::from(skip_first);
        pieces
            .into_iter()
            .skip(skip)
            .map(|line| {
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                String::from_utf8_lossy(line).into_owned()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    fn append(path: &Path, text: &str) {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    /// F64: only finished lines are returned, only once.
    #[test]
    fn tail_returns_each_finished_line_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = log_file(dir.path());
        let mut tail = LogTail::new(path.clone());
        assert!(tail.read_new().is_err());
        append(&path, "un\ndeux\ntro");
        assert_eq!(tail.read_new().unwrap(), ["un", "deux"]);
        assert!(tail.read_new().unwrap().is_empty());
        append(&path, "is\r\nquatre\n");
        assert_eq!(tail.read_new().unwrap(), ["trois", "quatre"]);
        // File reset: read again from the start.
        std::fs::write(&path, "neuf\n").unwrap();
        assert_eq!(tail.read_new().unwrap(), ["neuf"]);
    }

    /// F64: a big file is read only from its end, with no cut line.
    #[test]
    fn tail_of_a_big_file_starts_at_a_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = log_file(dir.path());
        let line = "x".repeat(99);
        let count = usize::try_from(TAIL_BYTES).unwrap() / 100 * 3;
        append(&path, &format!("{line}\n").repeat(count));
        let lines = LogTail::new(path).read_new().unwrap();
        assert!(!lines.is_empty() && lines.len() < count);
        assert!(lines.iter().all(|read| *read == line));
    }

    #[test]
    fn only_oversized_files_are_rotated() {
        assert!(!needs_rotation(0));
        assert!(!needs_rotation(MAX_LOG_SIZE));
        assert!(needs_rotation(MAX_LOG_SIZE + 1));
    }

    #[test]
    fn small_file_is_appended_to() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("disvoice");
        open_log_file(&data).unwrap().write_all(b"un\n").unwrap();
        open_log_file(&data).unwrap().write_all(b"deux\n").unwrap();
        let text = std::fs::read_to_string(log_file(&data)).unwrap();
        assert_eq!(text, "un\ndeux\n");
        assert!(!data.join(PREVIOUS_LOG_FILE).exists());
    }

    #[test]
    fn oversized_file_is_set_aside_at_launch() {
        let dir = tempfile::tempdir().unwrap();
        let big = vec![b'x'; usize::try_from(MAX_LOG_SIZE).unwrap() + 1];
        std::fs::write(dir.path().join(PREVIOUS_LOG_FILE), b"ancien").unwrap();
        std::fs::write(log_file(dir.path()), &big).unwrap();
        open_log_file(dir.path())
            .unwrap()
            .write_all(b"neuf\n")
            .unwrap();
        let current = std::fs::read_to_string(log_file(dir.path())).unwrap();
        assert_eq!(current, "neuf\n");
        let previous = std::fs::metadata(dir.path().join(PREVIOUS_LOG_FILE)).unwrap();
        assert_eq!(previous.len(), MAX_LOG_SIZE + 1);
    }
}
