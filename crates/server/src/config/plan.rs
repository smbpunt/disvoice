//! Plan d'application : les changements qui mènent de l'état courant au
//! document cible, leur texte en clair (F88) et les règles qui le refusent.

use std::collections::HashSet;

use disvoice_protocol::{CategoryId, ChannelId};

use super::describe::describe;
use super::diff::{Change, diff};
use super::document::{ConfigDocument, all_channels};

/// Nombre de messages d'un canal, fourni par l'appelant : une table en
/// test, la base dans `provisioning/` (T13), qui apporte la seconde
/// implémentation.
pub(crate) trait MessageCounts {
    /// Messages du canal ; 0 pour un canal inconnu.
    fn message_count(&self, channel: ChannelId) -> u64;
}

/// Plan refusé. Pour un identifiant inconnu, l'appelant qui a le texte le
/// situe avec `parse::locate` (ligne et colonne, F82).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PlanError {
    /// Le document cible porte un identifiant de canal que l'état ne
    /// connaît pas (F77).
    #[error(
        "identifiant de canal {0} inconnu : pour créer un canal, retirer sa ligne « id » \
         (le serveur l'écrira)"
    )]
    UnknownChannelId(ChannelId),
    /// Identifiant de catégorie inconnu (F77).
    #[error(
        "identifiant de catégorie {0} inconnu : pour créer une catégorie, retirer sa ligne « id » \
         (le serveur l'écrira)"
    )]
    UnknownCategoryId(CategoryId),
    /// Le document cible retire le dernier admin.
    #[error("le dernier admin ne peut pas être retiré : garder au moins une clé dans admins")]
    LastAdminRemoved,
    /// Le type d'un canal existant change : le serveur ne sait pas
    /// convertir un canal vocal en canal texte, ni l'inverse.
    #[error(
        "le type du canal {0} ne peut pas changer : retirer sa ligne « id » pour créer un \
         nouveau canal (l'ancien et son historique seront supprimés)"
    )]
    ChannelTypeChanged(ChannelId),
}

/// Changements validés et leur description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    changes: Vec<Change>,
    lines: Vec<String>,
}

#[allow(dead_code, reason = "appelé par provisioning/ (T13) et mirror/ (T14)")]
impl Plan {
    /// Plan qui mène de `current` (l'état du serveur) à `target`.
    pub(crate) fn new(
        current: &ConfigDocument,
        target: &ConfigDocument,
        counts: &dyn MessageCounts,
    ) -> Result<Self, PlanError> {
        check_ids(current, target)?;
        if target.admins().is_empty() && !current.admins().is_empty() {
            return Err(PlanError::LastAdminRemoved);
        }
        let changes = diff(current, target);
        check_types(&changes)?;
        let lines = changes
            .iter()
            .map(|change| describe(change, target, counts))
            .collect();
        Ok(Self { changes, lines })
    }

    /// Changements, dans l'ordre d'application.
    pub(crate) fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// Une phrase par changement.
    pub(crate) fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Texte en clair du plan, une ligne par changement.
    pub(crate) fn text(&self) -> String {
        if self.lines.is_empty() {
            return "aucun changement".to_owned();
        }
        self.lines
            .iter()
            .map(|line| format!("- {line}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Le plan supprime-t-il un canal ou une catégorie (F84, F89) ?
    pub(crate) fn has_deletions(&self) -> bool {
        self.changes.iter().any(Change::is_deletion)
    }
}

/// Tout identifiant du document cible existe dans l'état courant.
fn check_ids(current: &ConfigDocument, target: &ConfigDocument) -> Result<(), PlanError> {
    let known: HashSet<ChannelId> = all_channels(current.channels(), current.categories())
        .filter_map(|channel| channel.id)
        .collect();
    let unknown = all_channels(target.channels(), target.categories())
        .filter_map(|channel| channel.id)
        .find(|id| !known.contains(id));
    if let Some(id) = unknown {
        return Err(PlanError::UnknownChannelId(id));
    }
    let known: HashSet<CategoryId> = current.categories().iter().filter_map(|c| c.id).collect();
    let unknown = target
        .categories()
        .iter()
        .filter_map(|category| category.id)
        .find(|id| !known.contains(id));
    unknown.map_or(Ok(()), |id| Err(PlanError::UnknownCategoryId(id)))
}

/// Aucun canal existant ne change de type.
fn check_types(changes: &[Change]) -> Result<(), PlanError> {
    for change in changes {
        if let Change::UpdateChannel { id, from, to, .. } = change
            && from.kind.channel_type() != to.kind.channel_type()
        {
            return Err(PlanError::ChannelTypeChanged(*id));
        }
    }
    Ok(())
}
