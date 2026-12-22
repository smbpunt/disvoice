//! Startup decision, pure logic: from the database (empty or not), the
//! file on disk and the last synchronized version, what to do
//! before listening (F50, F52).

use disvoice_protocol::{FeatureState, PriorityAttenuation};

use crate::config::{
    ConfigDocument, DEFAULT_CONFIG, DocumentParts, LegacyFile, NetworkConfig, Problem,
    ServerSettings, legacy, parse,
};
use crate::link_preview::domains::DomainLists;
use crate::provisioning::InvalidConfig;

use super::sync::{FileChange, FileDecision, Mirror, Synced, change_from};

/// Has the database already been initialized?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Base {
    /// New database.
    Empty,
    /// Database already in service.
    Existing,
}

/// The configuration file on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OnDisk {
    /// No file.
    Absent,
    /// Its content.
    Present(String),
}

/// What the startup must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Startup {
    /// Empty database: created from the file (the default file, written
    /// first, if it was missing), then identifiers written into the file.
    Seed {
        /// Content of the file, to apply to the new database.
        change: FileChange,
        /// The file was missing: write the default file first.
        write_default: bool,
    },
    /// Existing database, valid file: its changes since the last
    /// synchronized version are applied (`None`: none), then the
    /// file is rewritten from the state.
    Sync {
        /// Last synchronized version.
        synced: Synced,
        /// Changes made in the file during the shutdown.
        change: Option<FileChange>,
    },
    /// Existing database, valid file but no synchronized version
    /// known: the database is authoritative, the file is rewritten from the state.
    Adopt(Synced),
    /// Existing database, file absent: written from the database.
    WriteFromBase(NetworkConfig),
    /// Existing database, file in the old format: set aside, new mirror
    /// written from the database with its network and its admins.
    ReplaceLegacy(LegacyFile),
    /// Existing database, invalid file: left intact and reported; the
    /// server starts on the last synchronized version.
    KeepInvalid {
        /// Last synchronized version.
        synced: Synced,
        /// Reason for the refusal.
        error: InvalidConfig,
    },
}

/// Startup impossible.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum StartupError {
    /// V1 file and empty database: it would be applied by deleting everything
    /// it does not describe; we do not guess.
    #[error(
        "the configuration file is in the old format (without \"config_version = 2\") and \
         the database is empty: write a version 2 file (delete the file to \
         start from the default file, fully commented)"
    )]
    LegacyOnEmptyBase,
    /// Invalid file and empty database.
    #[error("invalid configuration file: {0}")]
    InvalidOnEmptyBase(InvalidConfig),
    /// Invalid file, and no synchronized version to start from.
    #[error(
        "invalid configuration file, and no synchronized version in the data folder to \
         start anyway: {0}"
    )]
    InvalidWithoutSynced(InvalidConfig),
    /// The built-in default file is invalid: program defect.
    #[error("invalid default file: {0}")]
    DefaultFile(InvalidConfig),
}

/// Content of the file, classified.
enum Content {
    Current(Synced),
    Legacy(LegacyFile),
    Invalid(InvalidConfig),
}

fn classify(text: String) -> Content {
    match parse(&text) {
        Ok(document) => Content::Current(Synced { text, document }),
        Err(error) if error.problem == Problem::MissingVersion => match legacy(&text) {
            Ok(file) => Content::Legacy(file),
            Err(error) => Content::Invalid(error.into()),
        },
        Err(error) => Content::Invalid(error.into()),
    }
}

/// Decides the startup.
pub(crate) fn decide(
    base: Base,
    file: OnDisk,
    synced: Option<Synced>,
) -> Result<Startup, StartupError> {
    match base {
        Base::Empty => seed(file),
        Base::Existing => resume(file, synced),
    }
}

/// Empty database: the last synchronized version is the empty database, and the whole
/// file is to be applied.
fn seed(file: OnDisk) -> Result<Startup, StartupError> {
    let (text, write_default) = match file {
        OnDisk::Absent => (DEFAULT_CONFIG.to_owned(), true),
        OnDisk::Present(text) => (text, false),
    };
    let target = match classify(text) {
        Content::Current(target) => target,
        Content::Legacy(_) => return Err(StartupError::LegacyOnEmptyBase),
        Content::Invalid(error) if write_default => return Err(StartupError::DefaultFile(error)),
        Content::Invalid(error) => return Err(StartupError::InvalidOnEmptyBase(error)),
    };
    let change = empty_like(&target.document)
        .and_then(|empty| change_from(&empty, &target.text))
        .map_err(StartupError::InvalidOnEmptyBase)?;
    Ok(Startup::Seed {
        change,
        write_default,
    })
}

/// State of a new database that would carry the settings and network of the
/// file: no admin, no ban, no channel. An identifier of the file
/// is therefore unknown in it. The link previews and the attenuation of the
/// priority speaker are as a new database holds them (enabled and without
/// lists, 70 %): those of the file are applied from the first start (F398,
/// F399, F438).
fn empty_like(document: &ConfigDocument) -> Result<ConfigDocument, InvalidConfig> {
    let settings = ServerSettings {
        link_previews: FeatureState::Enabled,
        priority_attenuation: PriorityAttenuation::DEFAULT,
        ..document.settings().clone()
    };
    let parts = DocumentParts {
        settings,
        network: document.network().clone(),
        preview_domains: DomainLists::default(),
        admins: Vec::new(),
        bans: Vec::new(),
        channels: Vec::new(),
        categories: Vec::new(),
    };
    ConfigDocument::new(parts).map_err(|error| InvalidConfig {
        line: None,
        message: error.to_string(),
    })
}

/// Existing database.
fn resume(file: OnDisk, synced: Option<Synced>) -> Result<Startup, StartupError> {
    let text = match file {
        OnDisk::Absent => {
            let network = match synced {
                Some(synced) => synced.network().clone(),
                None => default_network()?,
            };
            return Ok(Startup::WriteFromBase(network));
        }
        OnDisk::Present(text) => text,
    };
    match (classify(text), synced) {
        (Content::Legacy(file), _) => Ok(Startup::ReplaceLegacy(file)),
        (Content::Current(file), None) => Ok(Startup::Adopt(file)),
        (Content::Invalid(error), None) => Err(StartupError::InvalidWithoutSynced(error)),
        (Content::Invalid(error), Some(synced)) => Ok(Startup::KeepInvalid { synced, error }),
        (Content::Current(file), Some(synced)) => {
            let mirror = Mirror::new(synced.clone());
            match mirror.on_file(&file.text) {
                FileDecision::Ignore => Ok(Startup::Sync {
                    synced,
                    change: None,
                }),
                FileDecision::Apply(change) => Ok(Startup::Sync {
                    synced,
                    change: Some(change),
                }),
                FileDecision::Reject(error) => Ok(Startup::KeepInvalid { synced, error }),
            }
        }
    }
}

/// Network of the default file.
fn default_network() -> Result<NetworkConfig, StartupError> {
    Synced::read(DEFAULT_CONFIG.to_owned())
        .map(|synced| synced.network().clone())
        .map_err(StartupError::DefaultFile)
}

#[cfg(test)]
mod tests;
