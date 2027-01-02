//! Mirror configuration file, watched (F52, F78 to F84): the file
//! follows the state and the state follows the file, live.
//!
//! The decisions are pure (`startup`, `sync`, `identity`, `options`); the watching
//! (`watch`) and the writes (`write`, `access`) are thin input/output layers, `settle`
//! being the only one to write the file and `record` its last synchronized
//! version;
//! parsing, difference, plan and application stay in
//! `config` and `provisioning`. `boot` prepares the startup, `run` is the
//! loop that runs afterwards.

mod access;
mod boot;
mod identity;
mod known;
mod options;
mod record;
mod run;
mod settle;
mod sieve;
mod startup;
mod sync;
mod watch;
mod write;

use std::path::{Path, PathBuf};

use disvoice_protocol::Timestamp;
use tokio::sync::mpsc;

pub(crate) use boot::{BootContext, Booted, boot};
pub(crate) use known::refuse_newer;
pub(crate) use run::{MirrorTask, spawn};

use crate::bootstrap::{BootstrapStore, InitialSettings};
use crate::config::{Change, ConfigDocument, ConfigOption, NetworkConfig, render};
use crate::provisioning::{
    self, Atomic, BACKUP_DIR, ConfigStateStore, ConfigWriter, FileApplied, ProvisioningError,
    Snapshot, Stamp, apply_changes, read_state, seed_and_apply,
};
use crate::storage::{Database, StoreError};
use identity::{Ids, with_already_created, with_created, with_homonyms, with_kept, with_unwritten};
use options::with_every_option;
use record::Record;
use settle::{Settled, recorded, settle};
use sieve::{Kept, Sieve};
use sync::{RewriteError, Synced};
use write::SYNCED_FILE;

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
    /// Synchronized version and state of the file.
    settled: Settled,
    /// Plan text and effects to announce.
    outcome: FileApplied,
}

/// What a file does to the database.
#[derive(Debug)]
enum Work {
    /// First start: the empty database is initialized, then takes everything
    /// the file says, in the same transaction.
    Seed(InitialSettings),
    /// Its changes since this one, the last synchronized version.
    Change(Box<Record>),
}

/// A file once in the database.
struct Done {
    outcome: FileApplied,
    /// The file, with what the database adds to it.
    file: Synced,
    /// What the file says, with the identifiers that the database gave.
    document: ConfigDocument,
    /// State of the database.
    state: ConfigDocument,
    /// Identifiers of blocks whose elements a client deleted.
    gone: Ids,
    /// What stays though its block was removed.
    kept: Kept,
    /// What the file says, and what was kept.
    with_kept: ConfigDocument,
}

impl Work {
    /// `file` is `disk`, the content of the configuration file, with the options
    /// that it is to receive.
    fn run<S>(
        &self,
        store: &mut S,
        (file, disk): (&Synced, &str),
        stamp: Stamp,
        backups: &Path,
    ) -> Result<Done, ProvisioningError>
    where
        S: ConfigStateStore + ConfigWriter + Atomic + Snapshot + BootstrapStore,
    {
        match self {
            Work::Seed(settings) => {
                let target = (&file.document, file.text.as_str());
                let outcome = seed_and_apply(store, settings, target, stamp)?;
                let state = read_state(store, file.network())?;
                let document = with_created(&file.document, &Ids::default(), &state)?;
                let file = with_every_option(&file.text, &state).unwrap_or_else(|error| {
                    // The database is created: the server starts all the same.
                    tracing::error!("options not added to the configuration file: {error}");
                    file.clone()
                });
                Ok(Done {
                    outcome,
                    file,
                    with_kept: document.clone(),
                    document,
                    state,
                    gone: Ids::default(),
                    kept: Kept::default(),
                })
            }
            Work::Change(record) => change(store, record, (file, disk), stamp, backups),
        }
    }
}

/// Applies the changes of `file` since `record`, but for what the file could not
/// know, not having been written (F629).
fn change<S>(
    store: &mut S,
    record: &Record,
    (file, disk): (&Synced, &str),
    stamp: Stamp,
    backups: &Path,
) -> Result<Done, ProvisioningError>
where
    S: ConfigStateStore + ConfigWriter + Atomic + Snapshot,
{
    let before = read_state(store, file.network())?;
    let synced = &record.synced.document;
    let known = Ids::of(synced);
    let gone = record.gone.with(&known.without(&Ids::of(&before)));
    let document = with_unwritten(&file.document, synced, &record.unwritten)?;
    let document = with_already_created(&document, &known.without(&gone), &before)?;
    let sieve = Sieve {
        text: disk,
        unwritten: &record.unwritten,
        gone: &gone,
    };
    let mut kept = Kept::default();
    let sift = |changes, state: &ConfigDocument| {
        let sifted = sieve.sift(changes, &document, state)?;
        kept = sifted.kept;
        Ok(sifted.changes)
    };
    let outcome = provisioning::apply_file(store, (synced, &document), sift, stamp, backups)?;
    let state = read_state(store, file.network())?;
    let document = with_created(&document, &Ids::of(&before), &state)?;
    Ok(Done {
        outcome,
        file: file.clone(),
        with_kept: with_kept(&document, synced, &kept.ids),
        document,
        state,
        gone,
        kept,
    })
}

/// Applies the changes of the file to the current state (backup before
/// any deletion), then rewrites it so that it describes the state:
/// identifiers of the creations, changes of the clients. `disk` is its content,
/// `None` if the default file could not even be written.
async fn apply_file(
    database: &Database,
    paths: &MirrorPaths,
    (file, disk): (Synced, Option<String>),
    work: Work,
    now: Timestamp,
) -> Result<Applied, MirrorError> {
    let backups = paths.backups.clone();
    let stamp = Stamp { now, author: None };
    let text = disk.clone().unwrap_or_else(|| file.text.clone());
    let done = database
        .call(move |store| work.run(store, (&file, &text), stamp, &backups))
        .await??;
    for kept in done.kept.names {
        tracing::warn!(
            "{kept} is no longer in {}, but stays: the server could not write its identifier \
             there, so it may have been renamed as well as removed. To rename it or to delete \
             it, use a client",
            paths.file.display()
        );
    }
    let documents = [&done.document, &done.with_kept];
    let record = recorded((&done.file, disk.as_deref()), &documents, &done.gone)?;
    Ok(Applied {
        settled: settle(paths, record, disk, &done.state).await?,
        outcome: done.outcome,
    })
}

/// Rewrites the file, whose content is `disk`, from the state, if it no longer
/// describes it (F80).
async fn rewrite_from_base(
    database: &Database,
    paths: &MirrorPaths,
    record: Record,
    disk: Option<String>,
) -> Result<Settled, MirrorError> {
    let state = state(database, record.synced.network()).await?;
    settle(paths, record, disk, &state).await
}

/// Rewrites from the state a file of which nothing is known: its settings give
/// way to those of the database, and its new blocks are left as they are. `disk`
/// is its content, without the options added to it.
async fn adopt(
    database: &Database,
    paths: &MirrorPaths,
    file: Synced,
    disk: Option<String>,
) -> Result<Settled, MirrorError> {
    let state = state(database, file.network()).await?;
    let document = with_homonyms(&file.document, &state).map_err(ProvisioningError::from)?;
    let record = recorded((&file, disk.as_deref()), &[&document], &Ids::default())?;
    settle(paths, record, disk, &state).await
}

/// Writes a new file, fully commented, from the state, in place of the one
/// whose content is `disk`. A file put back there, if this one cannot be
/// written, is still to receive `options`.
async fn render_from_base(
    database: &Database,
    paths: &MirrorPaths,
    (network, options): (&NetworkConfig, Vec<ConfigOption>),
    disk: Option<String>,
) -> Result<Settled, MirrorError> {
    let document = state(database, network).await?;
    let record = Record {
        options,
        ..Record::from(described(document.clone()))
    };
    settle(paths, record, disk, &document).await
}

/// The file that describes `document`, fully commented.
fn described(document: ConfigDocument) -> Synced {
    Synced {
        text: render(&document),
        document,
    }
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
