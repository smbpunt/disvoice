//! Startup with a mirror file: the decision of `startup`, executed
//! (database created, file applied, written or set aside) before listening.

use std::sync::Arc;

use disvoice_protocol::ServerPassword;

use super::identity::Ids;
use super::known::{filled, last_record, read_files};
use super::record::{Record, save};
use super::settle::{FileState, Settled, replace};
use super::startup::{Base, OnDisk, Startup, StartupError, decide};
use super::sync::{Mirror, Synced};
use super::watch::Watcher;
use super::write::{blocking, replace_if, set_aside};
use super::{
    MirrorError, MirrorPaths, Work, adopt, apply_file, apply_only, described, render_from_base,
    rewrite_from_base, state,
};
use crate::bootstrap::{BootstrapStore, initial_settings};
use crate::clock::Clock;
use crate::config::{Change, LegacyFile, NetworkConfig};
use crate::provisioning::{InvalidConfig, ProvisioningError};
use crate::server::StartError;
use crate::storage::Database;

/// Mirror ready: network to listen on, memory and file watching.
#[derive(Debug)]
pub(crate) struct Booted {
    /// Network of the file, read at this startup (F79).
    pub(crate) network: NetworkConfig,
    pub(super) mirror: Mirror,
    pub(super) watcher: Watcher,
}

/// What the startup needs.
pub(crate) struct BootContext<'a> {
    /// Access to the database.
    pub(crate) database: &'a Database,
    /// Mirror locations.
    pub(crate) paths: &'a MirrorPaths,
    /// Password of a new database (`DISVOICE_INITIAL_PASSWORD`).
    pub(crate) password: Option<ServerPassword>,
    /// Clock.
    pub(crate) clock: &'a Arc<dyn Clock>,
}

/// Prepares database and file before listening: the four startup cases
/// (empty database or not, file absent, older or version 3), plus an invalid
/// file on an existing database, kept intact and reported. A file that cannot
/// be written does not stop the server: it is said once, here (F629).
pub(crate) async fn boot(context: BootContext<'_>) -> Result<Booted, StartError> {
    let database = context.database;
    let base = if database.call(|store| store.is_initialized()).await?? {
        Base::Existing
    } else {
        Base::Empty
    };
    if base == Base::Existing && context.password.is_some() {
        tracing::info!("DISVOICE_INITIAL_PASSWORD ignored: the database already exists");
    }
    let (file, synced) = read_files(context.paths).await?;
    let synced = match (synced, base) {
        (Some(text), Base::Existing) => last_record(database, text, file.as_deref()).await?,
        (Some(_), Base::Empty) | (None, _) => None,
    };
    let on_disk = match (&file, &synced, base) {
        (Some(text), None, Base::Existing) => OnDisk::Present(filled(database, text).await?),
        (Some(text), _, _) => OnDisk::Present(text.clone()),
        (None, _, _) => OnDisk::Absent,
    };
    let decision = decide(base, on_disk, synced).map_err(|e| StartError::Config(e.to_string()))?;
    let mirror = execute(&context, decision, file).await?;
    if let Some(refusal) = mirror.refusal() {
        refusal.warn(&context.paths.file);
    }
    Ok(Booted {
        network: mirror.record().synced.network().clone(),
        watcher: Watcher::new(context.paths.file.clone(), mirror.disk()),
        mirror,
    })
}

/// Runs the decision; returns the mirror. `file` is the content on disk.
async fn execute(
    context: &BootContext<'_>,
    decision: Startup,
    file: Option<String>,
) -> Result<Mirror, StartError> {
    let (database, paths) = (context.database, context.paths);
    let path = paths.file.display();
    let settled = match decision {
        Startup::Seed {
            file,
            write_default,
        } => seed_from(context, file, write_default).await?,
        Startup::Sync {
            synced,
            change: Some(change),
        } => {
            if !change.changes.is_empty() {
                tracing::info!("{path} modified during the shutdown: changes applied");
            }
            let work = Work::Change(Box::new(synced.clone()));
            match apply(context, (change.file, file.clone()), work).await {
                Ok(settled) => settled,
                // What only the database refuses, such as the name of a role that
                // a client took meanwhile.
                Err(MirrorError::Provisioning(ProvisioningError::Invalid { line, message })) => {
                    let error = InvalidConfig { line, message };
                    return Ok(kept_invalid(context, synced, &error, file));
                }
                Err(error) => return Err(error.into()),
            }
        }
        Startup::Sync {
            synced,
            change: None,
        } => rewrite_from_base(database, paths, synced, file).await?,
        Startup::Adopt(adopted) => {
            tracing::warn!(
                "no synchronized version of {path}: the database is authoritative, the file is \
                 rewritten from it"
            );
            adopt(database, paths, adopted, file).await?
        }
        Startup::WriteFromBase(network, options) => {
            tracing::info!("{path} absent: written from the database");
            render_from_base(database, paths, (&network, options), None).await?
        }
        Startup::ReplaceLegacy(legacy) => return replace_legacy(context, legacy, file).await,
        Startup::KeepInvalid { synced, error } => {
            return Ok(kept_invalid(context, synced, &error, file));
        }
    };
    Ok(Mirror::new(settled))
}

/// A file refused on an existing database: left as it is, and the server runs
/// on `synced`.
fn kept_invalid(
    context: &BootContext<'_>,
    synced: Record,
    error: &InvalidConfig,
    file: Option<String>,
) -> Mirror {
    tracing::error!(
        "{} invalid, ignored (the file is not modified); starting on the \
         last synchronized version: {error}",
        context.paths.file.display()
    );
    Mirror::rejecting(synced, file, FileState::UpToDate)
}

/// Empty database: created from the file (the default file if missing),
/// identifiers written into the file.
async fn seed_from(
    context: &BootContext<'_>,
    file: Synced,
    write_default: bool,
) -> Result<Settled, StartError> {
    let mut disk = Some(file.text.clone());
    if write_default {
        // Tried again, and its failure told, once the database is created.
        if let Ok(true) = replace(context.paths, None, file.text.clone()).await {
            tracing::info!(
                "default configuration written to {}",
                context.paths.file.display()
            );
        } else {
            disk = None;
        }
    }
    let name = file.document.settings().name.clone();
    let now = context.clock.now();
    let settings = initial_settings(name, context.password.clone(), now).await?;
    let settled = apply(context, (file, disk), Work::Seed(settings))
        .await
        .map_err(refused)?;
    tracing::info!("first start: database created from the configuration");
    Ok(settled)
}

/// Applies a file, whose content on disk comes with it, and brings it up to
/// date.
async fn apply(
    context: &BootContext<'_>,
    file: (Synced, Option<String>),
    work: Work,
) -> Result<Settled, MirrorError> {
    let now = context.clock.now();
    let applied = apply_file(context.database, context.paths, file, work, now).await?;
    tracing::info!(
        "configuration applied from {}:\n{}",
        context.paths.file.display(),
        applied.outcome.summary
    );
    Ok(applied.settled)
}

/// A file refused once the database was created says where, like one refused at
/// its reading.
fn refused(error: MirrorError) -> StartError {
    match error {
        MirrorError::Provisioning(ProvisioningError::Invalid { line, message }) => {
            let error = InvalidConfig { line, message };
            StartError::Config(StartupError::InvalidFile(error).to_string())
        }
        error => error.into(),
    }
}

/// Older file on an existing database, whose content is `file`: copied aside;
/// the admins of a V1 file join the database; new mirror written from the
/// database with its network. The older file is replaced only at the end, in one
/// go: a failure on the way leaves it in place, and the next startup starts over.
async fn replace_legacy(
    context: &BootContext<'_>,
    legacy: LegacyFile,
    file: Option<String>,
) -> Result<Mirror, StartError> {
    let (database, paths) = (context.database, context.paths);
    let (path, text, version) = (paths.file.clone(), file.clone(), legacy.version);
    let aside = blocking(move || {
        // Written as it is, to know whether it can be: nothing else is done
        // otherwise, and would have to be done again at each startup.
        replace_if(&path, text.as_deref(), text.as_deref().unwrap_or_default())?;
        set_aside(&path, version)
    });
    let aside = match aside.await {
        Ok(aside) => aside,
        Err(error) => return keep_legacy(context, &legacy, file, error).await,
    };
    tracing::warn!(
        "{} is in an older format: copied to {}, new mirror written from the database",
        paths.file.display(),
        aside.display()
    );
    let admins = legacy.admins.iter().copied().map(Change::AddAdmin);
    let now = context.clock.now();
    apply_only(database, paths, &legacy.network, admins.collect(), now).await?;
    let settled = render_from_base(database, paths, (&legacy.network, Vec::new()), file).await?;
    Ok(Mirror::new(settled))
}

/// Older file that cannot be replaced: left as it is, like an invalid one, and
/// the server runs on the database.
async fn keep_legacy(
    context: &BootContext<'_>,
    legacy: &LegacyFile,
    file: Option<String>,
    error: std::io::Error,
) -> Result<Mirror, StartError> {
    tracing::warn!(
        "{} is in an older format and is ignored: it will be converted at the first startup \
         that can write it",
        context.paths.file.display()
    );
    let document = state(context.database, &legacy.network).await?;
    let synced = described(document);
    let record = Record {
        unwritten: Ids::of(&synced.document),
        ..Record::from(synced)
    };
    save(context.paths, &record, None).await?;
    Ok(Mirror::rejecting(
        record,
        file,
        FileState::Refused(error.into()),
    ))
}
