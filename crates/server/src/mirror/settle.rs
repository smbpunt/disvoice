//! The configuration file brought up to the state of the server: the only place
//! that writes it, and that deals with one that cannot be written (F629).
//!
//! The order matters, for a server stopped on the way to find out where it was:
//! the database, the last synchronized version (`record`), then the file.

use std::io::ErrorKind;
use std::path::Path;

use super::identity::Ids;
use super::options::unshown;
use super::record::{Record, save};
use super::sync::{RewriteError, Synced, rewrite};
use super::write::{blocking, replace_if};
use super::{MirrorError, MirrorPaths};
use crate::config::{ConfigDocument, ConfigOption};

/// Where a synchronization left things.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settled {
    /// Last synchronized version.
    pub(super) record: Record,
    /// Last known content of the file; `None`: there is none.
    pub(super) disk: Option<String>,
    /// Does it describe the state?
    pub(super) file: FileState,
}

/// Does the configuration file describe the state of the server?
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileState {
    /// Yes.
    UpToDate,
    /// Not yet: it was being edited. The edit will be applied, then the file
    /// written.
    Edited,
    /// No: the server cannot write it.
    Refused(Refusal),
}

/// Why the configuration file could not be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    reason: String,
    /// It stays so as long as the server runs: no need to try again by itself.
    pub(super) lasting: bool,
}

impl From<std::io::Error> for Refusal {
    fn from(error: std::io::Error) -> Self {
        Self {
            // A file mounted alone in a container cannot be replaced.
            lasting: matches!(
                error.kind(),
                ErrorKind::ResourceBusy | ErrorKind::CrossesDevices
            ),
            reason: error.to_string(),
        }
    }
}

impl Refusal {
    /// Tells the admin which file, and what to do; to be said once.
    pub(super) fn warn(&self, path: &Path) {
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        tracing::warn!(
            "{} cannot be written ({}): the server runs and still applies what is changed in it, \
             but cannot write there the identifiers, the new options and the changes made from \
             the clients, which stay safe in its data folder. To let it write, allow its user to \
             write in the folder {} and remove the read-only attribute of the file; in a \
             container, mount the whole folder, not the file alone, and not read-only. The file is \
             then brought up to date",
            path.display(),
            self.reason,
            parent.unwrap_or(Path::new(".")).display(),
        );
    }
}

/// Record of `file`, just handled, which is its content `disk` with the options
/// that it is to receive: `documents` are what it says with the identifiers that
/// it does not show, then that and what it should say. Among these identifiers,
/// `gone` are those of elements that a client deleted.
pub(super) fn recorded(
    (file, disk): (&Synced, Option<&str>),
    documents: &[&ConfigDocument],
    gone: &Ids,
) -> Result<Record, MirrorError> {
    let mut synced = file.clone();
    for document in documents {
        synced = rewrite(&synced, document)?.unwrap_or(synced);
    }
    let ids = Ids::of(&synced.document);
    let options = disk.map(|disk| unshown(disk, file).map_err(RewriteError::from));
    Ok(Record {
        options: options.transpose()?.unwrap_or_default(),
        unwritten: ids.without(&Ids::of(&file.document)),
        gone: gone.among(&ids),
        synced,
    })
}

/// Brings the file, whose content is `disk`, from `record` to `state`, its
/// comments kept (F80), and keeps the new synchronized version. Without a file
/// to write, or when it is being edited, `record` stays that version: the next
/// edit then undoes neither the creations nor the changes of the clients.
pub(super) async fn settle(
    paths: &MirrorPaths,
    mut record: Record,
    disk: Option<String>,
    state: &ConfigDocument,
) -> Result<Settled, MirrorError> {
    let wanted = rewrite(&record.synced, state)?.unwrap_or_else(|| record.synced.clone());
    if disk.as_ref() != Some(&wanted.text) {
        let ids = Ids::of(&record.synced.document);
        record.gone = record.gone.with(&ids.without(&Ids::of(state)));
        if disk.is_none() {
            record.unwritten = ids;
        }
        save(paths, &record, Some(&wanted.text)).await?;
        let file = match replace(paths, disk.clone(), wanted.text.clone()).await {
            Ok(true) => FileState::UpToDate,
            Ok(false) => FileState::Edited,
            Err(error) => FileState::Refused(error.into()),
        };
        if file != FileState::UpToDate {
            return Ok(Settled { record, disk, file });
        }
        if disk.is_some() {
            tell_added(&paths.file, &record.options);
        }
    }
    let record = Record::from(wanted);
    if let Err(error) = save(paths, &record, None).await {
        // The one kept just before announces this content: nothing is lost.
        tracing::warn!("keeping the last synchronized version: {error}");
    }
    Ok(Settled {
        disk: Some(record.synced.text.clone()),
        record,
        file: FileState::UpToDate,
    })
}

/// Says which options the file just received, once: it now has them.
fn tell_added(path: &Path, options: &[ConfigOption]) {
    if !options.is_empty() {
        let names: Vec<String> = options.iter().map(ConfigOption::to_string).collect();
        tracing::info!(
            "options added to {}, as the server has them: {}",
            path.display(),
            names.join(", ")
        );
    }
}

/// Writes `text` if the file still contains `expected`.
pub(super) async fn replace(
    paths: &MirrorPaths,
    expected: Option<String>,
    text: String,
) -> std::io::Result<bool> {
    let path = paths.file.clone();
    blocking(move || replace_if(&path, expected.as_deref(), &text)).await
}
