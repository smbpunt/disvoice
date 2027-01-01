//! Startup with a mirror file: the decision of `startup`, executed
//! (database created, file applied, written or set aside) before listening.

use std::sync::Arc;

use disvoice_protocol::ServerPassword;

use super::startup::{Base, Content, OnDisk, Startup, StartupError, classify, decide};
use super::sync::{Mirror, Synced};
use super::watch::Watcher;
use super::write::{blocking, read_optional, set_aside, write_atomic};
use super::{
    MirrorError, MirrorPaths, Work, apply_file, apply_only, render_from_base, rewrite_from_base,
    state,
};
use crate::bootstrap::{BootstrapStore, initial_settings};
use crate::clock::Clock;
use crate::config::{Change, LegacyFile, NetworkConfig, render};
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
/// file on an existing database, kept intact and reported.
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
        (Some(Last::Current(synced)), _) => Some(synced),
        (Some(Last::Older(network)), Base::Existing) => Some(described(database, &network).await?),
        (Some(Last::Older(_)), Base::Empty) | (None, _) => None,
    };
    let on_disk = file.clone().map_or(OnDisk::Absent, OnDisk::Present);
    let decision = decide(base, on_disk, synced).map_err(|e| StartError::Config(e.to_string()))?;
    let (mirror, known) = execute(&context, decision, file).await?;
    Ok(Booted {
        network: mirror.synced().network().clone(),
        watcher: Watcher::new(context.paths.file.clone(), &known),
        mirror,
    })
}

/// Last synchronized version, as the data folder holds it.
enum Last {
    Current(Synced),
    /// Of an older format: only its network still says something.
    Older(NetworkConfig),
}

/// Configuration file and last synchronized version; an
/// unreadable synchronized version is ignored.
async fn read_files(paths: &MirrorPaths) -> Result<(Option<String>, Option<Last>), StartError> {
    let (file, synced) = (paths.file.clone(), paths.synced.clone());
    let (file, synced) =
        blocking(move || Ok((read_optional(&file)?, read_optional(&synced)?))).await?;
    let synced = synced.and_then(|text| match classify(text) {
        Content::Current(synced) => Some(Last::Current(synced)),
        Content::Legacy(older) => Some(Last::Older(older.network)),
        Content::Invalid(error) => {
            tracing::warn!("last synchronized version unreadable, ignored: {error}");
            None
        }
    });
    Ok((file, synced))
}

/// What stands for a last synchronized version of an older format: the
/// database as it is, which nothing but the clients and that version changed.
async fn described(database: &Database, network: &NetworkConfig) -> Result<Synced, StartError> {
    let document = state(database, network).await?;
    let text = render(&document);
    Ok(Synced { text, document })
}

/// Runs the decision; returns the mirror and the content of the file on
/// disk.
async fn execute(
    context: &BootContext<'_>,
    decision: Startup,
    file: Option<String>,
) -> Result<(Mirror, String), StartError> {
    let (database, paths) = (context.database, context.paths);
    let path = paths.file.display();
    let synced = match decision {
        Startup::Seed {
            file,
            write_default,
        } => seed_from(context, file, write_default).await?,
        Startup::Sync {
            synced,
            change: Some(change),
        } => {
            tracing::info!("{path} modified during the shutdown: changes applied");
            match apply(
                context,
                change.file,
                Work::Change(Box::new(synced.document.clone())),
            )
            .await
            {
                Ok(synced) => synced,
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
        } => resync(context, synced).await?,
        Startup::Adopt(file) => {
            tracing::warn!(
                "no synchronized version of {path}: the database is authoritative, the file is \
                 rewritten from it"
            );
            resync(context, file).await?
        }
        Startup::WriteFromBase(network) => {
            tracing::info!("{path} absent: written from the database");
            render_from_base(database, paths, &network).await?
        }
        Startup::ReplaceLegacy(legacy) => replace_legacy(context, legacy).await?,
        Startup::KeepInvalid { synced, error } => {
            return Ok(kept_invalid(context, synced, &error, file));
        }
    };
    let known = synced.text.clone();
    Ok((Mirror::new(synced), known))
}

/// A file refused on an existing database: left as it is, and the server runs
/// on `synced`.
fn kept_invalid(
    context: &BootContext<'_>,
    synced: Synced,
    error: &InvalidConfig,
    file: Option<String>,
) -> (Mirror, String) {
    tracing::error!(
        "{} invalid, ignored (the file is not modified); starting on the \
         last synchronized version: {error}",
        context.paths.file.display()
    );
    let mut mirror = Mirror::new(synced);
    mirror.reject();
    (mirror, file.unwrap_or_default())
}

/// Empty database: created from the file (the default file if missing),
/// identifiers written into the file.
async fn seed_from(
    context: &BootContext<'_>,
    file: Synced,
    write_default: bool,
) -> Result<Synced, StartError> {
    let path = context.paths.file.clone();
    if write_default {
        let text = file.text.clone();
        blocking(move || write_atomic(&path, &text)).await?;
        tracing::info!(
            "default configuration written to {}",
            context.paths.file.display()
        );
    }
    let name = file.document.settings().name.clone();
    let now = context.clock.now();
    let settings = initial_settings(name, context.password.clone(), now).await?;
    let synced = apply(context, file, Work::Seed(settings))
        .await
        .map_err(refused)?;
    tracing::info!("first start: database created from the configuration");
    Ok(synced)
}

/// Applies a file and returns the new synchronized version.
async fn apply(context: &BootContext<'_>, file: Synced, work: Work) -> Result<Synced, MirrorError> {
    let now = context.clock.now();
    let applied = apply_file(context.database, context.paths, file, work, now).await?;
    tracing::info!(
        "configuration applied from {}:\n{}",
        context.paths.file.display(),
        applied.outcome.summary
    );
    Ok(applied.synced)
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

/// Rewrites the file if the database changed without it.
async fn resync(context: &BootContext<'_>, synced: Synced) -> Result<Synced, StartError> {
    match rewrite_from_base(context.database, context.paths, &synced).await? {
        // Already kept by the rewrite.
        Some(rewritten) => Ok(rewritten),
        None => {
            super::save_synced(context.paths, &synced.text).await?;
            Ok(synced)
        }
    }
}

/// Older file on an existing database: copied aside; the admins of a V1 file
/// join the database; new mirror written from the database with its network.
/// The older file is replaced only at the end, in one go: a failure on
/// the way leaves it in place, and the next startup starts over.
async fn replace_legacy(
    context: &BootContext<'_>,
    legacy: LegacyFile,
) -> Result<Synced, StartError> {
    let path = context.paths.file.clone();
    let version = legacy.version;
    let aside = blocking(move || set_aside(&path, version)).await?;
    tracing::warn!(
        "{} is in an older format: copied to {}, new mirror written from the database",
        context.paths.file.display(),
        aside.display()
    );
    let admins = legacy
        .admins
        .iter()
        .copied()
        .map(Change::AddAdmin)
        .collect();
    let now = context.clock.now();
    apply_only(
        context.database,
        context.paths,
        &legacy.network,
        admins,
        now,
    )
    .await?;
    Ok(render_from_base(context.database, context.paths, &legacy.network).await?)
}
