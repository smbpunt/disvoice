//! Backup of the database before an application that deletes something
//! (F84): timestamped copy in `backups/`, the 10 most recent kept.

use std::path::{Path, PathBuf};

use disvoice_protocol::Timestamp;

use crate::config::from_timestamp;
use crate::storage::StoreError;

/// Number of copies kept.
pub(crate) const KEPT_BACKUPS: usize = 10;

/// Start and end of the name of a copy.
const PREFIX: &str = "disvoice-";
const SUFFIX: &str = ".sqlite";

/// Possible copy numbers within the same millisecond (three digits).
const MAX_SEQUENCE: u32 = 1000;

/// Consistent copy of the whole database into a new file.
pub(crate) trait Snapshot {
    /// Writes the copy; the file must not exist.
    fn snapshot_into(&self, path: &Path) -> Result<(), StoreError>;
}

/// Backup failure: nothing is applied.
#[derive(Debug, thiserror::Error)]
pub(crate) enum BackupError {
    /// Folder unreadable or copy impossible to write or to delete.
    #[error("database backup: {0}")]
    Io(#[from] std::io::Error),
    /// The database could not be copied.
    #[error("database backup: {0}")]
    Store(#[from] StoreError),
}

/// Name of the copy made at `now`; `sequence` tells apart two copies of the
/// same millisecond. The alphabetical order of the names is the order of the dates.
pub(crate) fn backup_name(now: Timestamp, sequence: u32) -> String {
    format!("{PREFIX}{}{SUFFIX}", moment(now, sequence))
}

/// Date of a copy in its name, in UTC, and its `sequence` within the same
/// millisecond; their alphabetical order is the one of the dates.
pub(crate) fn moment(now: Timestamp, sequence: u32) -> String {
    let datetime = from_timestamp(now);
    let (date, time) = (datetime.date, datetime.time);
    let (year, month, day) = date.map_or((0, 0, 0), |d| (d.year, d.month, d.day));
    let (hour, minute, second, nanos) = time.map_or((0, 0, 0, 0), |t| {
        (
            t.hour,
            t.minute,
            t.second.unwrap_or(0),
            t.nanosecond.unwrap_or(0),
        )
    });
    let millis = nanos / 1_000_000;
    format!(
        "{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}.{millis:03}Z-{sequence:03}"
    )
}

/// First path of `dir` that is free, among the names of each sequence number.
pub(crate) fn free_path(
    dir: &Path,
    name: impl Fn(u32) -> String,
) -> Result<PathBuf, std::io::Error> {
    (0..MAX_SEQUENCE)
        .map(|sequence| dir.join(name(sequence)))
        .find(|path| !path.exists())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "too many backups within the same millisecond",
            )
        })
}

/// Copies to delete to keep only `keep`, the oldest
/// first. The other files of the folder are never targeted.
pub(crate) fn stale_backups(names: &[String], keep: usize) -> Vec<String> {
    let mut backups: Vec<&String> = names
        .iter()
        .filter(|name| name.starts_with(PREFIX) && name.ends_with(SUFFIX))
        .collect();
    backups.sort();
    let excess = backups.len().saturating_sub(keep);
    backups.into_iter().take(excess).cloned().collect()
}

/// Backs up the database into `dir` then deletes the surplus copies; returns the
/// path of the new copy. Blocking operations: to be run in the
/// database thread, before the transaction.
pub(crate) fn back_up<S: Snapshot>(
    store: &S,
    dir: &Path,
    now: Timestamp,
) -> Result<PathBuf, BackupError> {
    std::fs::create_dir_all(dir)?;
    let path = free_path(dir, |sequence| backup_name(now, sequence))?;
    store.snapshot_into(&path)?;
    tracing::info!("database backed up before deletion into {}", path.display());
    for stale in stale_backups(&file_names(dir)?, KEPT_BACKUPS) {
        std::fs::remove_file(dir.join(&stale))?;
        tracing::info!("old backup deleted: {stale}");
    }
    Ok(path)
}

/// Names of the files of a folder.
pub(crate) fn file_names(dir: &Path) -> Result<Vec<String>, std::io::Error> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        if let Ok(name) = entry?.file_name().into_string() {
            names.push(name);
        }
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_by_date_then_sequence() {
        let name = backup_name(Timestamp(1_796_493_600_250), 0);
        assert_eq!(name, "disvoice-20261205T180000.250Z-000.sqlite");
        let mut names = [
            backup_name(Timestamp(1_796_493_600_250), 1),
            backup_name(Timestamp(1_000), 0),
            name.clone(),
        ];
        names.sort();
        assert_eq!(names[0], backup_name(Timestamp(1_000), 0));
        assert_eq!(names[1], name);
    }

    #[test]
    fn only_the_oldest_backups_beyond_the_limit_are_removed() {
        let mut names: Vec<String> = (0..12)
            .map(|second| backup_name(Timestamp(second * 1000), 0))
            .collect();
        names.push("disvoice.sqlite".to_owned());
        names.push("notes.txt".to_owned());
        names.reverse();
        let stale = stale_backups(&names, KEPT_BACKUPS);
        assert_eq!(
            stale,
            [
                backup_name(Timestamp(0), 0),
                backup_name(Timestamp(1000), 0)
            ]
        );
        assert!(stale_backups(&names[..5], KEPT_BACKUPS).is_empty());
    }
}
