//! Startup decision, pure logic: from the database (empty or not), the
//! file on disk and the last synchronized version, what to do
//! before listening (F50, F52).

use crate::config::{DEFAULT_CONFIG, LegacyFile, NetworkConfig, Problem, legacy, parse, previous};
use crate::provisioning::InvalidConfig;

use super::record::Record;
use super::settle::{FileState, Settled};
use super::sync::{FileChange, FileDecision, Mirror, Synced};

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
        /// The file, to apply to the new database.
        file: Synced,
        /// The file was missing: write the default file first.
        write_default: bool,
    },
    /// Existing database, valid file: its changes since the last
    /// synchronized version are applied (`None`: none), then the
    /// file is rewritten from the state.
    Sync {
        /// Last synchronized version.
        synced: Record,
        /// Changes made in the file during the shutdown.
        change: Option<FileChange>,
    },
    /// Existing database, valid file but no synchronized version
    /// known: the database is authoritative, the file is rewritten from the state.
    Adopt(Synced),
    /// Existing database, file absent: written from the database.
    WriteFromBase(NetworkConfig),
    /// Existing database, file in an older format: set aside, new mirror
    /// written from the database with its network and its admins.
    ReplaceLegacy(LegacyFile),
    /// Existing database, invalid file: left intact and reported; the
    /// server starts on the last synchronized version.
    KeepInvalid {
        /// Last synchronized version.
        synced: Record,
        /// Reason for the refusal.
        error: InvalidConfig,
    },
}

/// Startup impossible.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum StartupError {
    /// Older file and empty database: it would be applied by deleting everything
    /// it does not describe; we do not guess.
    #[error(
        "the configuration file is in the old format (no \"config_version = 3\") and \
         the database is empty: write a version 3 file (delete the file to \
         start from the default file, fully commented)"
    )]
    LegacyOnEmptyBase,
    /// Invalid file, on an empty database or refused by an existing one.
    #[error("invalid configuration file: {0}")]
    InvalidFile(InvalidConfig),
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

/// A configuration text, classified.
pub(super) enum Content {
    Current(Synced),
    Legacy(LegacyFile),
    Invalid(InvalidConfig),
}

/// Classifies a configuration text.
pub(super) fn classify(text: String) -> Content {
    match parse(&text) {
        Ok(document) => Content::Current(Synced { text, document }),
        Err(error) => {
            let older = match error.problem {
                Problem::MissingVersion => legacy(&text),
                Problem::PreviousVersion => previous(&text),
                _ => return Content::Invalid(error.into()),
            };
            older.map_or_else(|error| Content::Invalid(error.into()), Content::Legacy)
        }
    }
}

/// Decides the startup.
pub(crate) fn decide(
    base: Base,
    file: OnDisk,
    synced: Option<Record>,
) -> Result<Startup, StartupError> {
    match base {
        Base::Empty => seed(file),
        Base::Existing => resume(file, synced),
    }
}

/// Empty database: the whole file is to be applied. What it changes is
/// computed from the database once it is created (`provisioning::seed`).
fn seed(file: OnDisk) -> Result<Startup, StartupError> {
    let (text, write_default) = match file {
        OnDisk::Absent => (DEFAULT_CONFIG.to_owned(), true),
        OnDisk::Present(text) => (text, false),
    };
    match classify(text) {
        Content::Current(file) => Ok(Startup::Seed {
            file,
            write_default,
        }),
        Content::Legacy(_) => Err(StartupError::LegacyOnEmptyBase),
        Content::Invalid(error) if write_default => Err(StartupError::DefaultFile(error)),
        Content::Invalid(error) => Err(StartupError::InvalidFile(error)),
    }
}

/// Existing database.
fn resume(file: OnDisk, synced: Option<Record>) -> Result<Startup, StartupError> {
    let text = match file {
        OnDisk::Absent => {
            let network = match synced {
                Some(record) => record.synced.network().clone(),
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
        (Content::Current(file), Some(synced)) => match last_seen(&synced).on_file(&file.text) {
            FileDecision::Ignore => Ok(Startup::Sync {
                synced,
                change: None,
            }),
            FileDecision::Apply(change) => Ok(Startup::Sync {
                synced,
                change: Some(change),
            }),
            FileDecision::Reject(error) => Ok(Startup::KeepInvalid { synced, error }),
        },
    }
}

/// The mirror as the server left it. Of a file that does not show every
/// identifier, the content itself is not known: whatever it is, it is compared
/// with what the server understood of it.
fn last_seen(record: &Record) -> Mirror {
    let complete = record.unwritten.is_empty();
    Mirror::new(Settled {
        disk: complete.then(|| record.synced.text.clone()),
        record: record.clone(),
        file: FileState::UpToDate,
    })
}

/// Network of the default file.
fn default_network() -> Result<NetworkConfig, StartupError> {
    Synced::read(DEFAULT_CONFIG.to_owned())
        .map(|synced| synced.network().clone())
        .map_err(StartupError::DefaultFile)
}

#[cfg(test)]
mod tests;
