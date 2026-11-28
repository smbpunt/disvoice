//! Démarrage avec un fichier miroir : la décision de `startup`, exécutée
//! (base créée, fichier appliqué, écrit ou mis de côté) avant d'écouter.

use std::sync::Arc;

use disvoice_protocol::ServerPassword;

use super::startup::{Base, OnDisk, Startup, decide};
use super::sync::{FileChange, Mirror, Synced};
use super::watch::Watcher;
use super::write::{blocking, read_optional, set_aside, write_atomic};
use super::{MirrorPaths, apply_file, apply_only, render_from_base, rewrite_from_base};
use crate::bootstrap::{BootstrapStore, InitialSettings, initial_settings};
use crate::clock::Clock;
use crate::config::{Change, LegacyFile, NetworkConfig};
use crate::hub::LayoutRevisions;
use crate::server::StartError;
use crate::storage::Database;

/// Miroir prêt : réseau à écouter, mémoire et surveillance du fichier.
#[derive(Debug)]
pub(crate) struct Booted {
    /// Réseau du fichier, lu à ce démarrage (F79).
    pub(crate) network: NetworkConfig,
    pub(super) mirror: Mirror,
    pub(super) watcher: Watcher,
}

/// Ce dont le démarrage a besoin.
pub(crate) struct BootContext<'a> {
    /// Accès à la base.
    pub(crate) database: &'a Database,
    /// Emplacements du miroir.
    pub(crate) paths: &'a MirrorPaths,
    /// Mot de passe d'une base neuve (`DISVOICE_INITIAL_PASSWORD`).
    pub(crate) password: Option<ServerPassword>,
    /// Horloge.
    pub(crate) clock: &'a Arc<dyn Clock>,
    /// Numéros des dispositions.
    pub(crate) revisions: &'a LayoutRevisions,
}

/// Prépare base et fichier avant d'écouter : les quatre cas de démarrage
/// (base vide ou non, fichier absent, V1 ou version 2), plus un fichier
/// invalide sur une base existante, gardé intact et signalé.
pub(crate) async fn boot(context: BootContext<'_>) -> Result<Booted, StartError> {
    let database = context.database;
    let base = if database.call(|store| store.is_initialized()).await?? {
        Base::Existing
    } else {
        Base::Empty
    };
    if base == Base::Existing && context.password.is_some() {
        tracing::info!("DISVOICE_INITIAL_PASSWORD ignoré : la base existe déjà");
    }
    let (file, synced) = read_files(context.paths).await?;
    let on_disk = file.clone().map_or(OnDisk::Absent, OnDisk::Present);
    let decision = decide(base, on_disk, synced).map_err(|e| StartError::Config(e.to_string()))?;
    let (mirror, known) = execute(&context, decision, file).await?;
    Ok(Booted {
        network: mirror.synced().network().clone(),
        watcher: Watcher::new(context.paths.file.clone(), &known),
        mirror,
    })
}

/// Fichier de configuration et dernière version synchronisée ; une
/// version synchronisée illisible est ignorée.
async fn read_files(paths: &MirrorPaths) -> Result<(Option<String>, Option<Synced>), StartError> {
    let (file, synced) = (paths.file.clone(), paths.synced.clone());
    let (file, synced) =
        blocking(move || Ok((read_optional(&file)?, read_optional(&synced)?))).await?;
    let synced = synced.and_then(|text| match Synced::read(text) {
        Ok(synced) => Some(synced),
        Err(error) => {
            tracing::warn!("dernière version synchronisée illisible, ignorée : {error}");
            None
        }
    });
    Ok((file, synced))
}

/// Exécute la décision ; rend le miroir et le contenu du fichier sur le
/// disque.
async fn execute(
    context: &BootContext<'_>,
    decision: Startup,
    file: Option<String>,
) -> Result<(Mirror, String), StartError> {
    let (database, paths) = (context.database, context.paths);
    let path = paths.file.display();
    let synced = match decision {
        Startup::Seed {
            change,
            write_default,
        } => seed_from(context, change, write_default).await?,
        Startup::Sync {
            synced: _,
            change: Some(change),
        } => {
            tracing::info!("{path} modifié pendant l'arrêt : changements appliqués");
            applied(context, change, None).await?
        }
        Startup::Sync {
            synced,
            change: None,
        } => resync(context, synced).await?,
        Startup::Adopt(file) => {
            tracing::warn!(
                "aucune version synchronisée de {path} : la base fait foi, le fichier est \
                 réécrit d'après elle"
            );
            resync(context, file).await?
        }
        Startup::WriteFromBase(network) => {
            tracing::info!("{path} absent : écrit depuis la base");
            render_from_base(database, paths, &network).await?
        }
        Startup::ReplaceLegacy(legacy) => replace_legacy(context, legacy).await?,
        Startup::KeepInvalid { synced, error } => {
            tracing::error!(
                "{path} invalide, ignoré (le fichier n'est pas modifié) ; démarrage sur la \
                 dernière version synchronisée : {error}"
            );
            let mut mirror = Mirror::new(synced);
            mirror.reject();
            return Ok((mirror, file.unwrap_or_default()));
        }
    };
    let known = synced.text.clone();
    Ok((Mirror::new(synced), known))
}

/// Base vide : créée depuis le fichier (le fichier par défaut s'il manque),
/// identifiants écrits dans le fichier.
async fn seed_from(
    context: &BootContext<'_>,
    change: FileChange,
    write_default: bool,
) -> Result<Synced, StartError> {
    let path = context.paths.file.clone();
    if write_default {
        let text = change.file.text.clone();
        blocking(move || write_atomic(&path, &text)).await?;
        tracing::info!(
            "configuration par défaut écrite dans {}",
            context.paths.file.display()
        );
    }
    let name = change.file.document.settings().name.clone();
    let now = context.clock.now();
    let settings = initial_settings(name, context.password.clone(), now).await?;
    let synced = applied(context, change, Some(settings)).await?;
    tracing::info!("premier démarrage : base créée depuis la configuration");
    Ok(synced)
}

/// Applique un fichier et rend la nouvelle version synchronisée. Avec
/// `seed` (base vide), la base est d'abord initialisée, dans la même
/// transaction.
async fn applied(
    context: &BootContext<'_>,
    change: FileChange,
    seed: Option<InitialSettings>,
) -> Result<Synced, StartError> {
    let now = context.clock.now();
    let applied = apply_file(
        context.database,
        context.paths,
        change,
        seed,
        now,
        context.revisions,
    )
    .await?;
    tracing::info!(
        "configuration appliquée depuis {} :\n{}",
        context.paths.file.display(),
        applied.outcome.summary
    );
    Ok(applied.synced)
}

/// Réécrit le fichier si la base a changé sans lui.
async fn resync(context: &BootContext<'_>, synced: Synced) -> Result<Synced, StartError> {
    match rewrite_from_base(context.database, context.paths, &synced).await? {
        // Déjà gardée par la réécriture.
        Some(rewritten) => Ok(rewritten),
        None => {
            super::save_synced(context.paths, &synced.text).await?;
            Ok(synced)
        }
    }
}

/// Fichier V1 sur une base existante : copié de côté ; ses admins
/// rejoignent la base ; miroir neuf écrit depuis la base avec son réseau.
/// Le fichier V1 n'est remplacé qu'à la fin, d'un seul coup : un échec en
/// route le laisse en place, et le démarrage suivant recommence.
async fn replace_legacy(
    context: &BootContext<'_>,
    legacy: LegacyFile,
) -> Result<Synced, StartError> {
    let path = context.paths.file.clone();
    let aside = blocking(move || set_aside(&path)).await?;
    tracing::warn!(
        "{} est à l'ancien format : copié dans {}, miroir neuf écrit depuis la base",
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
