//! Fichier de configuration miroir, surveillé (F52, F78 à F84) : le fichier
//! suit l'état et l'état suit le fichier, à chaud.
//!
//! Les décisions sont pures (`startup`, `sync`) ; la surveillance (`watch`)
//! et les écritures (`write`) sont de fines couches d'entrées/sorties ;
//! l'analyse, la différence, le plan et l'application restent dans
//! `config` et `provisioning`. `boot` prépare le démarrage, `run` est la
//! boucle qui tourne ensuite.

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
use sync::{FileChange, RewriteError, Synced, rewrite};
use write::{SYNCED_FILE, blocking, replace_if, write_atomic};

/// Lien des sessions vers le miroir : « un client a changé la
/// configuration, réécrire le fichier ».
#[derive(Debug, Clone)]
pub(crate) enum MirrorLink {
    /// Pas de fichier miroir (configuration fixée par le code).
    Off,
    /// Signal vers la boucle du miroir ; les signaux en attente se
    /// confondent.
    On(mpsc::Sender<()>),
}

impl MirrorLink {
    /// Lien et réception des signaux.
    pub(crate) fn channel() -> (Self, mpsc::Receiver<()>) {
        let (sender, receiver) = mpsc::channel(1);
        (Self::On(sender), receiver)
    }

    /// Signale un changement de la configuration en base.
    pub(crate) fn notify(&self) {
        match self {
            MirrorLink::Off => {}
            // Plein : un signal attend déjà. Fermé : le serveur s'arrête.
            MirrorLink::On(sender) => {
                let _ = sender.try_send(());
            }
        }
    }
}

/// Emplacements du miroir.
#[derive(Debug, Clone)]
pub(crate) struct MirrorPaths {
    /// Fichier de configuration surveillé.
    pub(crate) file: PathBuf,
    /// Dernière version synchronisée, dans le dossier de données.
    synced: PathBuf,
    /// Sauvegardes de la base avant suppression (F84).
    backups: PathBuf,
}

impl MirrorPaths {
    /// Fichier `file`, données dans `data_dir`.
    pub(crate) fn new(file: PathBuf, data_dir: &Path) -> Self {
        Self {
            file,
            synced: data_dir.join(SYNCED_FILE),
            backups: data_dir.join(BACKUP_DIR),
        }
    }
}

/// Échec d'une synchronisation ; le fichier n'est pas écrasé.
#[derive(Debug, thiserror::Error)]
pub(crate) enum MirrorError {
    /// Changements refusés ou application échouée.
    #[error(transparent)]
    Provisioning(#[from] ProvisioningError),
    /// Retouche du fichier impossible.
    #[error(transparent)]
    Rewrite(#[from] RewriteError),
    /// Lecture ou écriture d'un fichier.
    #[error("entrée/sortie : {0}")]
    Io(#[from] std::io::Error),
    /// Base indisponible.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<MirrorError> for crate::server::StartError {
    fn from(error: MirrorError) -> Self {
        Self::Config(error.to_string())
    }
}

/// Fichier appliqué puis réécrit.
#[derive(Debug)]
struct Applied {
    /// Nouvelle version synchronisée.
    synced: Synced,
    /// Texte écrit dans le fichier, s'il a été réécrit.
    written: Option<String>,
    /// Texte du plan et effets à annoncer.
    outcome: FileApplied,
    /// Numéro de la disposition écrite.
    revision: LayoutRevision,
}

/// Applique les changements du fichier à l'état courant (sauvegarde avant
/// toute suppression), puis le réécrit pour qu'il décrive l'état :
/// identifiants des créations, changements des clients. Avec `seed`, la
/// base vide est d'abord initialisée, dans la même transaction.
async fn apply_file(
    database: &Database,
    paths: &MirrorPaths,
    change: FileChange,
    seed: Option<InitialSettings>,
    now: Timestamp,
    revisions: &LayoutRevisions,
) -> Result<Applied, MirrorError> {
    let network = change.file.network().clone();
    let (changes, backups, revisions) = (change.changes, paths.backups.clone(), revisions.clone());
    let stamp = Stamp { now, author: None };
    let (outcome, revision, state) = database
        .call(move |store| {
            let outcome = match &seed {
                Some(settings) => seed_and_apply(store, settings, &network, &changes, stamp)?,
                None => apply_changes(store, &network, &changes, stamp, &backups)?,
            };
            let revision = revisions.next();
            Ok::<_, ProvisioningError>((outcome, revision, read_state(store, &network)?))
        })
        .await??;
    // Une édition arrivée entre-temps n'est pas écrasée : la version
    // synchronisée reste alors le fichier appliqué, pour que l'édition
    // suivante ne défasse ni les créations ni les changements des clients.
    let (synced, written) = match rewrite(&change.file, &state)? {
        Some(rewritten) => match replace(paths, &change.file.text, &rewritten.text).await? {
            Some(text) => (rewritten, Some(text)),
            None => (change.file, None),
        },
        None => (change.file, None),
    };
    save_synced(paths, &synced.text).await?;
    Ok(Applied {
        synced,
        written,
        outcome,
        revision,
    })
}

/// Réécrit le fichier depuis l'état, s'il ne le décrit plus (F80) ; rend la
/// nouvelle version synchronisée si le fichier a été écrit. Une édition en
/// cours n'est pas écrasée : elle sera appliquée, puis réécrite à son tour.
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

/// Écrit un fichier neuf, entièrement commenté, depuis l'état.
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

/// Applique des changements sans réécrire le fichier.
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

/// État de la base, avec le réseau du fichier.
async fn state(
    database: &Database,
    network: &NetworkConfig,
) -> Result<crate::config::ConfigDocument, MirrorError> {
    let network = network.clone();
    Ok(database
        .call(move |store| read_state(store, &network))
        .await??)
}

/// Remplace le fichier s'il contient encore `expected` ; rend le texte
/// écrit.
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

/// Garde la dernière version synchronisée dans le dossier de données.
async fn save_synced(paths: &MirrorPaths, text: &str) -> Result<(), MirrorError> {
    let (path, text) = (paths.synced.clone(), text.to_owned());
    Ok(blocking(move || write_atomic(&path, &text)).await?)
}
