//! Application plan: the changes that lead from the current state to the
//! target document, their plain text (F88) and the rules that refuse it.

use std::collections::HashSet;

use disvoice_protocol::{CategoryId, ChannelId, CleanupCount};

use super::describe::describe;
use super::diff::{Change, diff};
use super::document::{ConfigDocument, all_channels};

/// Number of messages of a channel, provided by the caller: a table in
/// tests, the database in `provisioning/` (T13), which brings the second
/// implementation.
pub(crate) trait MessageCounts {
    /// Messages of the channel; 0 for an unknown channel.
    fn message_count(&self, channel: ChannelId) -> u64;
    /// What the retention of the channel in the target document removes
    /// right away when it differs from the current one (F258); nothing for
    /// an unknown channel.
    fn retention_cut(&self, channel: ChannelId) -> CleanupCount;
    /// What the retention of the direct messages in the target document
    /// removes right away when it differs from the current one (F368).
    fn direct_cut(&self) -> CleanupCount;
}

/// Does `change` lose data: a deleted channel or category, or a retention
/// that removes messages or files right away (F258, F367)?
fn loses_data(change: &Change, counts: &dyn MessageCounts) -> bool {
    if let Change::UpdateChannel { id, from, to, .. } = change
        && (from.keep_files, from.keep_messages) != (to.keep_files, to.keep_messages)
    {
        return counts.retention_cut(*id) != CleanupCount::default();
    }
    if let Change::SetDirectKeep { .. } = change {
        return counts.direct_cut() != CleanupCount::default();
    }
    change.is_deletion()
}

/// Refused plan. For an unknown identifier, the caller that has the text
/// locates it with `parse::locate` (line and column, F82).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum PlanError {
    /// The target document carries a channel identifier that the state does not
    /// know (F77).
    #[error(
        "identifiant de canal {0} inconnu : pour créer un canal, retirer sa ligne « id » \
         (le serveur l'écrira)"
    )]
    UnknownChannelId(ChannelId),
    /// Unknown category identifier (F77).
    #[error(
        "identifiant de catégorie {0} inconnu : pour créer une catégorie, retirer sa ligne « id » \
         (le serveur l'écrira)"
    )]
    UnknownCategoryId(CategoryId),
    /// The target document removes the last admin.
    #[error("le dernier admin ne peut pas être retiré : garder au moins une clé dans admins")]
    LastAdminRemoved,
    /// The type of an existing channel changes: the server cannot
    /// convert a voice channel into a text channel, nor the reverse.
    #[error(
        "le type du canal {0} ne peut pas changer : retirer sa ligne « id » pour créer un \
         nouveau canal (l'ancien et son historique seront supprimés)"
    )]
    ChannelTypeChanged(ChannelId),
}

/// Validated changes and their description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    changes: Vec<Change>,
    lines: Vec<String>,
    /// For each change, whether it loses data.
    losses: Vec<bool>,
}

impl Plan {
    /// Plan leading from `current` (the server state) to `target`.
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
        let losses = changes
            .iter()
            .map(|change| loses_data(change, counts))
            .collect();
        Ok(Self {
            changes,
            lines,
            losses,
        })
    }

    /// Changes, in application order.
    pub(crate) fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// One sentence per change.
    pub(crate) fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Plain text of the plan, one line per change.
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

    /// For each change, does it lose data (channel, category, messages or
    /// files of a shortened retention)?
    pub(crate) fn losses(&self) -> &[bool] {
        &self.losses
    }

    /// Does the plan delete a channel, a category, or messages and files
    /// through a shortened retention (F84, F89, F258)?
    pub(crate) fn has_deletions(&self) -> bool {
        self.losses.iter().any(|loses| *loses)
    }
}

/// Every identifier of the target document exists in the current state.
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

/// No existing channel changes type.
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
