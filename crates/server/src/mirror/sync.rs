//! Mirror decisions, pure logic: what to do with a file content,
//! with a database change, and how to patch the file so that it
//! describes the state (F52, F80 to F82).
//!
//! A change of the file is its difference with the last
//! synchronized version, carried over to the current state by `provisioning`; never the
//! whole file imposed on the state. What the clients changed while
//! the file was invalid is therefore not undone.

use disvoice_protocol::{ChannelId, RoleId};
use toml_edit::DocumentMut;

use crate::config::{
    Change, ConfigDocument, NetworkConfig, ParseError, PatchError, RoleChange, ServerFacts, diff,
    parse, patch,
};
use crate::provisioning::{InvalidConfig, plan_for};

use super::identity::with_unwritten;
use super::options::with_options;
use super::record::Record;
use super::settle::{FileState, Refusal, Settled};

/// Content of the file: its text, comments included, and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Synced {
    /// Text of the file.
    pub(crate) text: String,
    /// Document it describes.
    pub(crate) document: ConfigDocument,
}

impl Synced {
    /// Reads a version 3 text.
    pub(crate) fn read(text: String) -> Result<Self, InvalidConfig> {
        Ok(Self::parse(&text)?)
    }

    /// The same, with the kind of problem.
    pub(super) fn parse(text: &str) -> Result<Self, ParseError> {
        let document = parse(text)?;
        Ok(Self {
            text: text.to_owned(),
            document,
        })
    }

    /// Network described by the file.
    pub(crate) fn network(&self) -> &NetworkConfig {
        self.document.network()
    }
}

/// Changes of a file to apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileChange {
    /// The file read, with the options that it is to receive.
    pub(crate) file: Synced,
    /// Its difference with the last synchronized version; empty if only
    /// the comments changed.
    pub(crate) changes: Vec<Change>,
    /// The `[network]` section changed: reported, without live effect (F79).
    pub(crate) network_changed: bool,
}

/// What to do with a file content, stable over two reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileDecision {
    /// Nothing: it is the last synchronized version.
    Ignore,
    /// Invalid file: reported in the logs, never overwritten (F82).
    Reject(InvalidConfig),
    /// Changes to apply to the database, then file to rewrite.
    Apply(FileChange),
}

/// What to do when a client changed the configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BaseDecision {
    /// Rewrite the file from the state (F80).
    Rewrite,
    /// Wait: the file is invalid or in conflict, we do not touch it;
    /// its changes will be rewritten once the file is fixed.
    Wait,
}

/// Was the last content of the file accepted?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileStatus {
    /// It was applied.
    Accepted,
    /// It was refused: the file stays as it is.
    Rejected,
}

/// Memory of the mirror: last synchronized version, state of the file.
#[derive(Debug, Clone)]
pub(crate) struct Mirror {
    settled: Settled,
    status: FileStatus,
}

/// Nothing known of the server: the mirror plans are only used to validate the
/// file by itself.
struct NoFacts;

impl ServerFacts for NoFacts {
    fn role_holders(&self, _role: RoleId) -> usize {
        0
    }

    fn message_count(&self, _channel: ChannelId) -> u64 {
        0
    }

    fn retention_cut(&self, _channel: ChannelId) -> disvoice_protocol::CleanupCount {
        disvoice_protocol::CleanupCount::default()
    }

    fn direct_cut(&self) -> disvoice_protocol::CleanupCount {
        disvoice_protocol::CleanupCount::default()
    }
}

impl Mirror {
    /// Mirror whose last synchronization gave this.
    pub(crate) fn new(settled: Settled) -> Self {
        Self {
            settled,
            status: FileStatus::Accepted,
        }
    }

    /// Mirror of a file whose content `disk` is refused, as is any that is not
    /// of the current version.
    pub(crate) fn rejecting(record: Record, disk: Option<String>, file: FileState) -> Self {
        let mut mirror = Self::new(Settled { record, disk, file });
        mirror.reject();
        mirror
    }

    /// Last synchronized version.
    pub(crate) fn record(&self) -> &Record {
        &self.settled.record
    }

    /// Last known content of the file; `None`: there is none.
    pub(crate) fn disk(&self) -> Option<&str> {
        self.settled.disk.as_deref()
    }

    /// Why the file could not be written, if the last try failed.
    pub(crate) fn refusal(&self) -> Option<&Refusal> {
        match &self.settled.file {
            FileState::Refused(refusal) => Some(refusal),
            FileState::UpToDate | FileState::Edited => None,
        }
    }

    /// Is the writing of the file to be tried again, without waiting for a
    /// change?
    pub(crate) fn is_owed(&self) -> bool {
        let late = match &self.settled.file {
            FileState::UpToDate => false,
            FileState::Edited => true,
            FileState::Refused(refusal) => !refusal.lasting,
        };
        late && self.status == FileStatus::Accepted
    }

    /// Decision on the content `text` of the file.
    pub(crate) fn on_file(&self, text: &str) -> FileDecision {
        if self.status == FileStatus::Accepted && Some(text) == self.disk() {
            return FileDecision::Ignore;
        }
        match change_from(self.record(), text) {
            Ok(change) => FileDecision::Apply(change),
            Err(error) => FileDecision::Reject(error),
        }
    }

    /// Decision when the database changed.
    pub(crate) fn on_base_change(&self) -> BaseDecision {
        match self.status {
            FileStatus::Accepted => BaseDecision::Rewrite,
            FileStatus::Rejected => BaseDecision::Wait,
        }
    }

    /// The last content of the file is refused.
    pub(crate) fn reject(&mut self) {
        self.status = FileStatus::Rejected;
    }

    /// There is no file any more: it is to be written, whatever it was.
    pub(crate) fn file_gone(&mut self) {
        self.settled.disk = None;
        self.settled.file = FileState::Edited;
        self.status = FileStatus::Accepted;
    }

    /// A synchronization was done.
    pub(crate) fn settle(&mut self, settled: Settled) {
        *self = Self::new(settled);
    }
}

/// Changes of `text` since `record`, validated: syntax, known
/// identifiers, last admin, unchanged channel type; each refusal located.
pub(super) fn change_from(record: &Record, text: &str) -> Result<FileChange, InvalidConfig> {
    let file = with_options(text, &record.options, &record.synced.document)?;
    change_to(record, file, text)
}

/// Changes of `file` since `record`; `text` is its content on disk.
pub(super) fn change_to(
    record: &Record,
    file: Synced,
    text: &str,
) -> Result<FileChange, InvalidConfig> {
    let synced = &record.synced.document;
    let document = with_unwritten(&file.document, synced, &record.unwritten)?;
    let plan = plan_for(synced, &document, text, &NoFacts)?;
    Ok(FileChange {
        network_changed: file.network() != synced.network(),
        changes: plan.changes().to_vec(),
        file,
    })
}

/// Patching impossible: engine defect, the file is not written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum RewriteError {
    /// The text of the file is not TOML.
    #[error("unreadable file: {0}")]
    Toml(String),
    /// An element to patch is missing from the file.
    #[error(transparent)]
    Patch(#[from] PatchError),
    /// The patched file is not valid.
    #[error("invalid patched file: {0}")]
    Parse(#[from] ParseError),
}

/// File `file` patched to describe `state`, comments kept and
/// identifiers of the created elements written (F80); `None` if it already
/// describes it. `state` must be read with the network of the file; what has no
/// identifier there has no more one in the file, and is left as it is.
pub(crate) fn rewrite(
    file: &Synced,
    state: &ConfigDocument,
) -> Result<Option<Synced>, RewriteError> {
    let mut changes = diff(&file.document, state);
    changes.retain(|change| match change {
        Change::CreateChannel { channel, .. } => channel.id.is_some(),
        Change::CreateCategory { id, .. } => id.is_some(),
        Change::Role(RoleChange::Create { role, .. }) => role.id.is_some(),
        _ => true,
    });
    if changes.is_empty() {
        return Ok(None);
    }
    let mut toml: DocumentMut = file
        .text
        .parse()
        .map_err(|error: toml_edit::TomlError| RewriteError::Toml(error.to_string()))?;
    patch(&mut toml, &changes)?;
    let text = toml.to_string();
    let document = parse(&text)?;
    Ok(Some(Synced { text, document }))
}

#[cfg(test)]
mod tests;
