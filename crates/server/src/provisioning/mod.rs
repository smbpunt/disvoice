//! Configuration complète du serveur (F83, F84, F87 à F89) : lire l'état
//! en TOML, planifier un TOML sans rien modifier, l'appliquer en entier ou
//! pas du tout.
//!
//! Le moteur est `crate::config` (analyse, différence, plan, révision) ; ce
//! module le relie à la base (`state`, `apply`, `backup`) et aux sessions
//! (`effects`). Deux portes d'entrée : les requêtes du protocole
//! (`requests`, autorisées par `Action::ManageConfig`) et le fichier miroir
//! (`apply_changes`, changements déjà calculés).

mod apply;
mod backup;
mod describe;
mod effects;
mod requests;
mod seed;
mod state;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use disvoice_protocol::{
    ChangeAction, ConfigChange, ConfigText, DeletionPolicy, ErrorCode, ValidationError,
};

pub(crate) use apply::{Atomic, ConfigWriter, Effects, Stamp};
pub(crate) use backup::Snapshot;
pub(crate) use effects::publish;
pub(crate) use requests::{apply_config, get_config, plan_config};
pub(crate) use seed::seed_and_apply;
pub(crate) use state::{ConfigStateStore, read_state};

use crate::config::{
    Change, ConfigDocument, ConfigRevision, Element, MessageCounts, NetworkConfig, ParseError,
    Plan, PlanError, locate, parse, rebase, render,
};
use crate::net::internal;
use crate::storage::StoreError;
use apply::ApplyError;
use backup::{BackupError, back_up};
use describe::describe;
use state::ChannelCounts;

/// Dossier des sauvegardes, dans le dossier de données.
pub(crate) const BACKUP_DIR: &str = "backups";

/// Révision telle qu'elle circule dans le protocole.
type WireRevision = disvoice_protocol::ConfigRevision;

/// TOML refusé : sa ligne si elle est connue, et la raison en clair (F82).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) struct InvalidConfig {
    /// Ligne en cause.
    pub(crate) line: Option<u32>,
    /// Raison en clair.
    pub(crate) message: String,
}

impl std::fmt::Display for InvalidConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(f, "ligne {line} : {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

/// Refus ou échec d'une configuration.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ProvisioningError {
    /// TOML refusé, avec sa ligne si elle est connue.
    #[error("configuration invalide : {message}")]
    Invalid {
        /// Ligne en cause.
        line: Option<u32>,
        /// Raison en clair.
        message: String,
    },
    /// L'état a changé depuis la révision de base ; voici la courante.
    #[error("révision périmée, révision courante {0}")]
    Conflict(ConfigRevision),
    /// Le plan supprime quelque chose et les suppressions sont refusées.
    #[error("suppressions refusées")]
    DeletionsNotAllowed,
    /// La configuration courante ne tient pas dans un `ConfigText`.
    #[error("configuration trop grande")]
    TooLarge,
    /// Un résumé de changement sort des bornes du protocole.
    #[error("résumé de changement invalide : {0}")]
    Summary(#[from] ValidationError),
    /// Échec pendant l'application, transaction annulée.
    #[error(transparent)]
    Apply(#[from] ApplyError),
    /// Sauvegarde impossible, rien n'est appliqué.
    #[error(transparent)]
    Backup(#[from] BackupError),
    /// Erreur de stockage.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<InvalidConfig> for ProvisioningError {
    fn from(InvalidConfig { line, message }: InvalidConfig) -> Self {
        ProvisioningError::Invalid { line, message }
    }
}

impl From<ProvisioningError> for ErrorCode {
    fn from(error: ProvisioningError) -> Self {
        match error {
            ProvisioningError::Invalid { line, message } => {
                ErrorCode::InvalidConfig { line, message }
            }
            ProvisioningError::Conflict(revision) => ErrorCode::ConfigConflict {
                revision: revision.into(),
            },
            ProvisioningError::DeletionsNotAllowed => ErrorCode::DeletionsNotAllowed,
            ProvisioningError::TooLarge => ErrorCode::ConfigTooLarge,
            error @ (ProvisioningError::Summary(_)
            | ProvisioningError::Apply(_)
            | ProvisioningError::Backup(_)
            | ProvisioningError::Store(_)) => internal(error),
        }
    }
}

/// Un TOML planifié sur l'état courant.
#[derive(Debug)]
pub(crate) struct Planned {
    /// Révision de l'état sur lequel porte le plan.
    pub(crate) revision: ConfigRevision,
    /// Document voulu.
    pub(crate) target: ConfigDocument,
    /// Changements validés.
    pub(crate) plan: Plan,
    /// Changements tels qu'envoyés au client.
    pub(crate) changes: Vec<ConfigChange>,
}

/// Une demande d'application.
#[derive(Debug, Clone)]
pub(crate) struct ApplyRequest {
    /// TOML voulu.
    pub(crate) text: String,
    /// Révision sur laquelle le TOML a été écrit.
    pub(crate) base: WireRevision,
    /// Suppressions acceptées ou non (F89).
    pub(crate) deletions: DeletionPolicy,
    /// Date et auteur.
    pub(crate) stamp: Stamp,
    /// Dossier des sauvegardes.
    pub(crate) backup_dir: PathBuf,
}

/// Résultat d'une application réussie.
#[derive(Debug)]
pub(crate) struct Outcome {
    /// Nouvelle révision.
    pub(crate) revision: ConfigRevision,
    /// Changements appliqués.
    pub(crate) changes: Vec<ConfigChange>,
    /// Ce qu'il faut annoncer aux sessions.
    pub(crate) effects: Effects,
    /// Texte du plan, pour les logs.
    pub(crate) summary: String,
}

/// Configuration courante, en TOML commenté, et sa révision. Sans les
/// commentaires si le fichier commenté dépasse la taille d'un `ConfigText`.
pub(crate) fn current_config<S: ConfigStateStore>(
    store: &S,
    network: &NetworkConfig,
) -> Result<(ConfigText, ConfigRevision), ProvisioningError> {
    let document = read_state(store, network)?;
    let text = ConfigText::new(render(&document))
        .or_else(|_| ConfigText::new(crate::config::canonical(&document)))
        .map_err(|_| ProvisioningError::TooLarge)?;
    Ok((text, ConfigRevision::of(&document)))
}

/// Analyse un TOML ; l'erreur porte sa ligne (F82).
pub(crate) fn parse_text(text: &str) -> Result<ConfigDocument, InvalidConfig> {
    Ok(parse(text)?)
}

/// Planifie `target`, lu dans `text`, sur `current`, sans rien modifier ;
/// un refus est situé dans le texte quand il vise un élément.
pub(crate) fn plan_for(
    current: &ConfigDocument,
    target: &ConfigDocument,
    text: &str,
    counts: &dyn MessageCounts,
) -> Result<Plan, InvalidConfig> {
    Plan::new(current, target, counts).map_err(|error| refused_plan(text, error))
}

/// Plan qui mène l'état courant à `text`, sans rien modifier. Refusé si
/// l'état a changé depuis `base` ou si le TOML touche à `[network]`.
pub(crate) fn plan_text<S: ConfigStateStore>(
    store: &S,
    network: &NetworkConfig,
    text: &str,
    base: WireRevision,
) -> Result<Planned, ProvisioningError> {
    let target = parse_text(text)?;
    let current = read_state(store, network)?;
    let revision = ConfigRevision::of(&current);
    if WireRevision::from(revision) != base {
        return Err(ProvisioningError::Conflict(revision));
    }
    let counts = ChannelCounts::read(store)?;
    let plan = plan_for(&current, &target, text, &counts)?;
    let changes = describe(&plan, &current)?;
    if changes
        .iter()
        .any(|change| change.action == ChangeAction::Restart)
    {
        return Err(ProvisioningError::Invalid {
            line: None,
            message: NETWORK_READ_ONLY.to_owned(),
        });
    }
    Ok(Planned {
        revision,
        target,
        plan,
        changes,
    })
}

const NETWORK_READ_ONLY: &str = "la section [network] ne se change pas par le protocole : la \
     modifier dans le fichier du serveur, elle sera lue au prochain redémarrage";

/// Planifie puis applique `request` en une transaction, après une
/// sauvegarde s'il y a des suppressions. La révision est vérifiée avant
/// toute écriture ; rien n'est écrit si quoi que ce soit échoue.
pub(crate) fn apply_text<S>(
    store: &mut S,
    network: &NetworkConfig,
    request: &ApplyRequest,
) -> Result<Outcome, ProvisioningError>
where
    S: ConfigStateStore + ConfigWriter + Atomic + Snapshot,
{
    let planned = plan_text(store, network, &request.text, request.base)?;
    let deletes = |change: &ConfigChange| change.action == ChangeAction::Delete;
    match request.deletions {
        DeletionPolicy::Refuse if planned.changes.iter().any(deletes) => {
            return Err(ProvisioningError::DeletionsNotAllowed);
        }
        DeletionPolicy::Refuse | DeletionPolicy::Allow => {}
    }
    let effects = execute(
        store,
        &planned.plan,
        &planned.target,
        request.stamp,
        &request.backup_dir,
    )?;
    Ok(Outcome {
        revision: ConfigRevision::of(&read_state(store, network)?),
        changes: planned.changes,
        effects,
        summary: planned.plan.text(),
    })
}

/// Changements du fichier miroir appliqués : texte du plan et effets.
#[derive(Debug)]
pub(crate) struct FileApplied {
    /// Texte du plan, pour les logs.
    pub(crate) summary: String,
    /// Ce qu'il faut annoncer aux sessions.
    pub(crate) effects: Effects,
}

/// Applique à l'état courant des changements déjà calculés : ceux du
/// fichier miroir depuis sa dernière version synchronisée (F81). L'état est
/// lu avec le réseau du fichier, qui ne change donc jamais ici (F79). Ce
/// que les clients ont changé entre-temps reste ; un changement qui vise un
/// élément disparu est refusé en entier.
pub(crate) fn apply_changes<S>(
    store: &mut S,
    network: &NetworkConfig,
    changes: &[Change],
    stamp: Stamp,
    backup_dir: &std::path::Path,
) -> Result<FileApplied, ProvisioningError>
where
    S: ConfigStateStore + ConfigWriter + Atomic + Snapshot,
{
    let (plan, target) = plan_changes(store, network, changes)?;
    let effects = execute(store, &plan, &target, stamp, backup_dir)?;
    Ok(FileApplied {
        summary: plan.text(),
        effects,
    })
}

/// Plan des changements du fichier rebasés sur l'état courant, et l'état
/// visé.
fn plan_changes<S: ConfigStateStore>(
    store: &S,
    network: &NetworkConfig,
    changes: &[Change],
) -> Result<(Plan, ConfigDocument), ProvisioningError> {
    let current = read_state(store, network)?;
    let target = rebase(&current, changes).map_err(conflict)?;
    let counts = ChannelCounts::read(store)?;
    let plan = Plan::new(&current, &target, &counts).map_err(conflict)?;
    Ok((plan, target))
}

/// Sauvegarde s'il y a perte de données, puis application en une
/// transaction.
fn execute<S>(
    store: &mut S,
    plan: &Plan,
    target: &ConfigDocument,
    stamp: Stamp,
    backup_dir: &std::path::Path,
) -> Result<Effects, ProvisioningError>
where
    S: ConfigWriter + Atomic + Snapshot,
{
    if plan.changes().is_empty() {
        return Ok(Effects::default());
    }
    // Deux notions voulues : toute suppression (admin, bannissement compris)
    // demande l'accord par le protocole (F89) ; seule une perte de données
    // (canal, catégorie) justifie une sauvegarde (F84, décision T9).
    if plan.has_deletions() {
        back_up(store, backup_dir, stamp.now)?;
    }
    Ok(store.atomically(|store| apply::apply(store, plan, target, stamp))?)
}

/// Changements du fichier inapplicables à l'état courant.
fn conflict(error: impl std::fmt::Display) -> ProvisioningError {
    ProvisioningError::Invalid {
        line: None,
        message: format!("en conflit avec l'état du serveur : {error}"),
    }
}

/// Erreur d'analyse : ligne, raison et colonne.
impl From<ParseError> for InvalidConfig {
    fn from(error: ParseError) -> Self {
        InvalidConfig {
            line: u32::try_from(error.location.line).ok(),
            message: format!("{} (colonne {})", error.problem, error.location.column),
        }
    }
}

/// Plan refusé, situé dans le texte quand il vise un élément.
fn refused_plan(text: &str, error: PlanError) -> InvalidConfig {
    let element = match &error {
        PlanError::UnknownChannelId(id) | PlanError::ChannelTypeChanged(id) => {
            Some(Element::Channel(*id))
        }
        PlanError::UnknownCategoryId(id) => Some(Element::Category(*id)),
        PlanError::LastAdminRemoved => None,
    };
    let line = element
        .and_then(|element| locate(text, &element, 0))
        .and_then(|location| u32::try_from(location.line).ok());
    InvalidConfig {
        line,
        message: error.to_string(),
    }
}
