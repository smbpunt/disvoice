//! Configuration complète du serveur par le protocole (F83, F84, F87 à
//! F89) : lire l'état en TOML, planifier un TOML reçu sans rien modifier,
//! l'appliquer en entier ou pas du tout.
//!
//! Le moteur est `crate::config` (analyse, différence, plan, révision) ; ce
//! module le relie à la base (`state`, `apply`, `backup`) et aux sessions
//! (`effects`). Les trois requêtes sont autorisées par
//! `Action::ManageConfig`, et leurs réponses vont au seul demandeur.

mod apply;
mod backup;
mod effects;
mod state;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use disvoice_protocol::{
    ChangeAction, ChangeSummary, ConfigChange, ConfigText, DeletionPolicy, ErrorCode,
    ServerMessage, ValidationError,
};

pub(crate) use apply::{Atomic, ConfigWriter};
pub(crate) use backup::Snapshot;
pub(crate) use state::ConfigStateStore;

use crate::config::{
    Change, ConfigDocument, ConfigRevision, Element, NetworkConfig, ParseError, Plan, PlanError,
    locate, parse, render,
};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use crate::storage::StoreError;
use apply::{ApplyError, Effects, Stamp};
use backup::{BackupError, back_up};
use state::{ChannelCounts, read_state};

/// Dossier des sauvegardes, dans le dossier de données.
pub(crate) const BACKUP_DIR: &str = "backups";

/// Révision telle qu'elle circule dans le protocole.
type WireRevision = disvoice_protocol::ConfigRevision;

/// Refus ou échec d'une requête de configuration.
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

/// Plan qui mène l'état courant à `text`, sans rien modifier. Refusé si
/// l'état a changé depuis `base` ou si le TOML touche à `[network]`.
pub(crate) fn plan_text<S: ConfigStateStore>(
    store: &S,
    network: &NetworkConfig,
    text: &str,
    base: WireRevision,
) -> Result<Planned, ProvisioningError> {
    let target = parse(text).map_err(invalid_text)?;
    let current = read_state(store, network)?;
    let revision = ConfigRevision::of(&current);
    if WireRevision::from(revision) != base {
        return Err(ProvisioningError::Conflict(revision));
    }
    let counts = ChannelCounts::read(store)?;
    let plan = Plan::new(&current, &target, &counts).map_err(|error| refused_plan(text, error))?;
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
    // Deux notions voulues : toute suppression (admin, bannissement compris)
    // demande l'accord (F89) ; seule une perte de données (canal, catégorie)
    // justifie une sauvegarde (F84, décision T9).
    if planned.plan.has_deletions() {
        back_up(store, &request.backup_dir, request.stamp.now)?;
    }
    let effects = store
        .atomically(|store| apply::apply(store, &planned.plan, &planned.target, request.stamp))?;
    Ok(Outcome {
        revision: ConfigRevision::of(&read_state(store, network)?),
        changes: planned.changes,
        effects,
        summary: planned.plan.text(),
    })
}

/// Erreur d'analyse : ligne, raison et colonne.
fn invalid_text(error: ParseError) -> ProvisioningError {
    ProvisioningError::Invalid {
        line: u32::try_from(error.location.line).ok(),
        message: format!("{} (colonne {})", error.problem, error.location.column),
    }
}

/// Plan refusé, situé dans le texte quand il vise un élément.
fn refused_plan(text: &str, error: PlanError) -> ProvisioningError {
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
    ProvisioningError::Invalid {
        line,
        message: error.to_string(),
    }
}

/// Changements du plan tels qu'envoyés au client.
fn describe(plan: &Plan, current: &ConfigDocument) -> Result<Vec<ConfigChange>, ValidationError> {
    plan.changes()
        .iter()
        .zip(plan.lines())
        .map(|(change, line)| {
            Ok(ConfigChange {
                action: action_of(change, current),
                summary: ChangeSummary::new(line.as_str())?,
            })
        })
        .collect()
}

/// Nature d'un changement ; un bannissement d'une clé déjà bannie en
/// change la fin.
fn action_of(change: &Change, current: &ConfigDocument) -> ChangeAction {
    match change {
        Change::CreateCategory { .. } | Change::CreateChannel { .. } | Change::AddAdmin(_) => {
            ChangeAction::Create
        }
        Change::Ban(ban) => {
            let known = current
                .bans()
                .iter()
                .any(|b| b.public_key == ban.public_key);
            if known {
                ChangeAction::Modify
            } else {
                ChangeAction::Create
            }
        }
        Change::DeleteCategory { .. }
        | Change::DeleteChannel { .. }
        | Change::RemoveAdmin(_)
        | Change::Unban(_) => ChangeAction::Delete,
        Change::SetNetwork(_) => ChangeAction::Restart,
        Change::RenameServer { .. }
        | Change::SetMaxUsers { .. }
        | Change::SetDefaultBitrate { .. }
        | Change::RenameCategory { .. }
        | Change::MoveCategory { .. }
        | Change::RenameChannel { .. }
        | Change::MoveChannel { .. }
        | Change::UpdateChannel { .. } => ChangeAction::Modify,
    }
}

/// `get_config` : la configuration courante, au seul demandeur (F87).
pub(crate) async fn get_config(context: &Context, caller: Caller) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageConfig)?;
    let network = context.network.clone();
    let (toml, revision) = context
        .database
        .call(move |store| current_config(store, &network))
        .await
        .map_err(internal)??;
    let revision = revision.into();
    reply(context, caller, ServerMessage::Config { toml, revision }).await
}

/// `plan_config` : ce qu'appliquer ce TOML changerait, sans rien modifier
/// (F88).
pub(crate) async fn plan_config(
    context: &Context,
    caller: Caller,
    toml: ConfigText,
    base: WireRevision,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageConfig)?;
    let network = context.network.clone();
    let planned = context
        .database
        .call(move |store| plan_text(store, &network, toml.as_str(), base))
        .await
        .map_err(internal)??;
    let message = ServerMessage::ConfigPlan {
        revision: planned.revision.into(),
        changes: planned.changes,
    };
    reply(context, caller, message).await
}

/// `apply_config` : applique ce TOML en entier ou pas du tout (F83, F84,
/// F89), répond au demandeur puis annonce les effets à chacun.
pub(crate) async fn apply_config(
    context: &Context,
    caller: Caller,
    toml: ConfigText,
    base: WireRevision,
    deletions: DeletionPolicy,
) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageConfig)?;
    let network = context.network.clone();
    let request = ApplyRequest {
        text: toml.into_inner(),
        base,
        deletions,
        stamp: Stamp {
            now: context.clock.now(),
            author: Some(caller.user_id),
        },
        backup_dir: context.data_dir.join(BACKUP_DIR),
    };
    let revisions = context.layout_revisions.clone();
    // Numérotée dans le thread de la base, comme toute disposition écrite.
    let (outcome, revision) = context
        .database
        .call(move |store| {
            let outcome = apply_text(store, &network, &request)?;
            Ok::<_, ProvisioningError>((outcome, revisions.next()))
        })
        .await
        .map_err(internal)??;
    tracing::info!(
        "configuration appliquée par l'utilisateur {} :\n{}",
        caller.user_id,
        outcome.summary
    );
    let message = ServerMessage::ConfigApplied {
        revision: outcome.revision.into(),
        changes: outcome.changes,
    };
    reply(context, caller, message).await?;
    effects::publish(context, outcome.effects, revision).await
}

/// Réponse au seul demandeur, avant son `ack`.
async fn reply(context: &Context, caller: Caller, message: ServerMessage) -> Result<(), ErrorCode> {
    context
        .hub
        .send_to(caller.user_id, message)
        .await
        .map_err(internal)
}
