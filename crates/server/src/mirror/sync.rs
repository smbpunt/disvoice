//! Mirror decisions, pure logic: what to do with a file content,
//! with a database change, and how to patch the file so that it
//! describes the state (F52, F80 to F82).
//!
//! A change of the file is its difference with the last
//! synchronized version, carried over to the current state by `provisioning`; never the
//! whole file imposed on the state. What the clients changed while
//! the file was invalid is therefore not undone.

use disvoice_protocol::{ChannelId, RoleKind, RoleName};
use toml_edit::DocumentMut;

use crate::config::{
    Change, ConfigDocument, NetworkConfig, ParseError, PatchError, ServerFacts, diff, parse, patch,
};
use crate::provisioning::{InvalidConfig, parse_text, plan_for};

/// Content of the file: its text, comments included, and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Synced {
    /// Text of the file.
    pub(crate) text: String,
    /// Document it describes.
    pub(crate) document: ConfigDocument,
}

impl Synced {
    /// Reads a version 2 text.
    pub(crate) fn read(text: String) -> Result<Self, InvalidConfig> {
        let document = parse_text(&text)?;
        Ok(Self { text, document })
    }

    /// Network described by the file.
    pub(crate) fn network(&self) -> &NetworkConfig {
        self.document.network()
    }
}

/// Changes of a file to apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileChange {
    /// The file read.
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

/// Does the file follow the state?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileStatus {
    /// The file is the last synchronized version.
    InSync,
    /// Its last content was refused.
    Rejected,
}

/// Memory of the mirror: last synchronized version, state of the file.
#[derive(Debug, Clone)]
pub(crate) struct Mirror {
    synced: Synced,
    status: FileStatus,
}

/// Nothing known of the server: the mirror plans are only used to validate the
/// file by itself, and the roles that it quotes are checked when it is applied.
struct NoFacts;

impl ServerFacts for NoFacts {
    fn role_kind(&self, _name: &RoleName) -> Option<RoleKind> {
        Some(RoleKind::Custom)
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
    /// Synchronized mirror.
    pub(crate) fn new(synced: Synced) -> Self {
        Self {
            synced,
            status: FileStatus::InSync,
        }
    }

    /// Last synchronized version.
    pub(crate) fn synced(&self) -> &Synced {
        &self.synced
    }

    /// Decision on the content `text` of the file.
    pub(crate) fn on_file(&self, text: &str) -> FileDecision {
        if self.status == FileStatus::InSync && text == self.synced.text {
            return FileDecision::Ignore;
        }
        match change_from(&self.synced.document, text) {
            Ok(change) => FileDecision::Apply(change),
            Err(error) => FileDecision::Reject(error),
        }
    }

    /// Decision when the database changed.
    pub(crate) fn on_base_change(&self) -> BaseDecision {
        match self.status {
            FileStatus::InSync => BaseDecision::Rewrite,
            FileStatus::Rejected => BaseDecision::Wait,
        }
    }

    /// The last content of the file is refused.
    pub(crate) fn reject(&mut self) {
        self.status = FileStatus::Rejected;
    }

    /// File and database agree again on `synced`.
    pub(crate) fn settle(&mut self, synced: Synced) {
        self.synced = synced;
        self.status = FileStatus::InSync;
    }
}

/// Changes of `text` since `synced`, validated: syntax, known
/// identifiers, last admin, unchanged channel type; each refusal located.
pub(crate) fn change_from(
    synced: &ConfigDocument,
    text: &str,
) -> Result<FileChange, InvalidConfig> {
    let file = Synced::read(text.to_owned())?;
    let plan = plan_for(synced, &file.document, text, &NoFacts)?;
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
/// describes it. `state` must be read with the network of the file.
pub(crate) fn rewrite(
    file: &Synced,
    state: &ConfigDocument,
) -> Result<Option<Synced>, RewriteError> {
    let changes = diff(&file.document, state);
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
