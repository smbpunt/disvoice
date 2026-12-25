//! Mirror configuration file, watched (F52, F78 to F84): the file
//! follows the state and the state follows the file, live.
//!
//! The decisions are pure (`startup`, `sync`); the watching (`watch`)
//! and the writes (`write`) are thin input/output layers;
//! parsing, difference, plan and application stay in
//! `config` and `provisioning`. `boot` prepares the startup, `run` is the
//! loop that runs afterwards.

mod boot;
mod run;
mod startup;
mod sync;
mod watch;
mod write;

use std::path::{Path, PathBuf};

use disvoice_protocol::Timestamp;
use tokio::sync::mpsc;

pub(crate) use boot::{BootContext, Booted, boot};
pub(crate) use run::{MirrorTask, spawn};

use crate::bootstrap::InitialSettings;
use crate::config::{Change, NetworkConfig, render};
use crate::hub::{LayoutRevision, LayoutRevisions};
use crate::provisioning::{
    BACKUP_DIR, FileApplied, ProvisioningError, Stamp, apply_changes, read_state, seed_and_apply,
};
use crate::storage::{Database, StoreError};
use sync::{RewriteError, Synced, rewrite};
use write::{SYNCED_FILE, blocking, replace_if, write_atomic};

/// Link from the sessions to the mirror: "a client changed the
/// configuration, rewrite the file".
#[derive(Debug, Clone)]
pub(crate) enum MirrorLink {
    /// No mirror file (configuration fixed by the code).
    Off,
    /// Signal to the mirror loop; pending signals
    /// merge.
    On(mpsc::Sender<()>),
}

impl MirrorLink {
    /// Link and reception of the signals.
    pub(crate) fn channel() -> (Self, mpsc::Receiver<()>) {
        let (sender, receiver) = mpsc::channel(1);
        (Self::On(sender), receiver)
    }

    /// Signals a change of the configuration in the database.
    pub(crate) fn notify(&self) {
        match self {
            MirrorLink::Off => {}
            // Full: a signal is already waiting. Closed: the server is stopping.
            MirrorLink::On(sender) => {
                let _ = sender.try_send(());
            }
        }
    }
}

/// Mirror locations.
#[derive(Debug, Clone)]
pub(crate) struct MirrorPaths {
    /// Watched configuration file.
    pub(crate) file: PathBuf,
    /// Last synchronized version, in the data folder.
    synced: PathBuf,
    /// Backups of the database before deletion (F84).
    backups: PathBuf,
}

impl MirrorPaths {
    /// File `file`, data in `data_dir`.
    pub(crate) fn new(file: PathBuf, data_dir: &Path) -> Self {
        Self {
            file,
            synced: data_dir.join(SYNCED_FILE),
            backups: data_dir.join(BACKUP_DIR),
        }
    }
}

/// Failure of a synchronization; the file is not overwritten.
#[derive(Debug, thiserror::Error)]
pub(crate) enum MirrorError {
    /// Changes refused or application failed.
    #[error(transparent)]
    Provisioning(#[from] ProvisioningError),
    /// Patching of the file impossible.
    #[error(transparent)]
    Rewrite(#[from] RewriteError),
    /// Reading or writing of a file.
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    /// Database unavailable.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<MirrorError> for crate::server::StartError {
    fn from(error: MirrorError) -> Self {
        Self::Config(error.to_string())
    }
}

/// File applied then rewritten.
#[derive(Debug)]
struct Applied {
    /// New synchronized version.
    synced: Synced,
    /// Text written to the file, if it was rewritten.
    written: Option<String>,
    /// Plan text and effects to announce.
    outcome: FileApplied,
    /// Number of the layout written.
    revision: LayoutRevision,
}

/// What a file does to the database.
#[derive(Debug)]
enum Work {
    /// First start: the empty database is initialized, then takes everything
    /// the file says, in the same transaction.
    Seed(InitialSettings),
    /// Its changes since the last synchronized version.
    Change(Vec<Change>),
}

/// Applies the changes of the file to the current state (backup before
/// any deletion), then rewrites it so that it describes the state:
/// identifiers of the creations, changes of the clients.
async fn apply_file(
    database: &Database,
    paths: &MirrorPaths,
    file: Synced,
    work: Work,
    now: Timestamp,
    revisions: &LayoutRevisions,
) -> Result<Applied, MirrorError> {
    let (target, backups, revisions) = (file.clone(), paths.backups.clone(), revisions.clone());
    let stamp = Stamp { now, author: None };
    let (outcome, revision, state) = database
        .call(move |store| {
            let network = target.network();
            let outcome = match &work {
                Work::Seed(settings) => {
                    seed_and_apply(store, settings, (&target.document, &target.text), stamp)?
                }
                Work::Change(changes) => apply_changes(store, network, changes, stamp, &backups)?,
            };
            let revision = revisions.next();
            Ok::<_, ProvisioningError>((outcome, revision, read_state(store, network)?))
        })
        .await??;
    // An edit that arrived in the meantime is not overwritten: the synchronized
    // version then stays the applied file, so that the next
    // edit undoes neither the creations nor the changes of the clients.
    let (synced, written) = match rewrite(&file, &state)? {
        Some(rewritten) => match replace(paths, &file.text, &rewritten.text).await? {
            Some(text) => (rewritten, Some(text)),
            None => (file, None),
        },
        None => (file, None),
    };
    save_synced(paths, &synced.text).await?;
    Ok(Applied {
        synced,
        written,
        outcome,
        revision,
    })
}

/// Rewrites the file from the state, if it no longer describes it (F80); returns the
/// new synchronized version if the file was written. An edit in
/// progress is not overwritten: it will be applied, then rewritten in its turn.
async fn rewrite_from_base(
    database: &Database,
    paths: &MirrorPaths,
    synced: &Synced,
) -> Result<Option<Synced>, MirrorError> {
    let state = state(database, synced.network()).await?;
    let Some(rewritten) = rewrite(synced, &state)? else {
        return Ok(None);
    };
    if replace(paths, &synced.text, &rewritten.text)
        .await?
        .is_none()
    {
        return Ok(None);
    }
    save_synced(paths, &rewritten.text).await?;
    Ok(Some(rewritten))
}

/// Writes a new file, fully commented, from the state.
async fn render_from_base(
    database: &Database,
    paths: &MirrorPaths,
    network: &NetworkConfig,
) -> Result<Synced, MirrorError> {
    let document = state(database, network).await?;
    let synced = Synced {
        text: render(&document),
        document,
    };
    let (path, text) = (paths.file.clone(), synced.text.clone());
    blocking(move || write_atomic(&path, &text)).await?;
    save_synced(paths, &synced.text).await?;
    Ok(synced)
}

/// Applies changes without rewriting the file.
async fn apply_only(
    database: &Database,
    paths: &MirrorPaths,
    network: &NetworkConfig,
    changes: Vec<Change>,
    now: Timestamp,
) -> Result<FileApplied, MirrorError> {
    let (network, backups) = (network.clone(), paths.backups.clone());
    let stamp = Stamp { now, author: None };
    Ok(database
        .call(move |store| apply_changes(store, &network, &changes, stamp, &backups))
        .await??)
}

/// State of the database, with the network of the file.
async fn state(
    database: &Database,
    network: &NetworkConfig,
) -> Result<crate::config::ConfigDocument, MirrorError> {
    let network = network.clone();
    Ok(database
        .call(move |store| read_state(store, &network))
        .await??)
}

/// Replaces the file if it still contains `expected`; returns the text
/// written.
async fn replace(
    paths: &MirrorPaths,
    expected: &str,
    text: &str,
) -> Result<Option<String>, MirrorError> {
    let (path, expected, text) = (paths.file.clone(), expected.to_owned(), text.to_owned());
    Ok(blocking(move || {
        let written = replace_if(&path, &expected, &text)?;
        Ok(written.then_some(text))
    })
    .await?)
}

/// Keeps the last synchronized version in the data folder.
async fn save_synced(paths: &MirrorPaths, text: &str) -> Result<(), MirrorError> {
    let (path, text) = (paths.synced.clone(), text.to_owned());
    Ok(blocking(move || write_atomic(&path, &text)).await?)
}
