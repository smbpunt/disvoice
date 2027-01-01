//! Application plan: the changes that lead from the current state to the
//! target document, their plain text (F88) and the rules that refuse it.

use std::collections::HashSet;

use disvoice_protocol::{CategoryId, ChannelId, CleanupCount, RoleKind, RoleName};

use super::describe::describe;
use super::diff::{Change, diff};
use super::document::{ConfigDocument, NamedOwn, all_channels};

/// What the plan needs to know of the server besides its configuration,
/// provided by the caller: a table in tests, the database in `provisioning/`.
pub(crate) trait ServerFacts {
    /// Kind of the role of this name, whatever its case; `None` if there is
    /// none.
    fn role_kind(&self, name: &RoleName) -> Option<RoleKind>;
    /// Messages of the channel; 0 for an unknown channel.
    fn message_count(&self, channel: ChannelId) -> u64;
    /// What the retention that applies to the channel in the target document
    /// removes right away when it differs from the current one (F258), whatever
    /// says so; nothing for an unknown channel.
    fn retention_cut(&self, channel: ChannelId) -> CleanupCount;
    /// What the retention of the direct messages in the target document
    /// removes right away when it differs from the current one (F368).
    fn direct_cut(&self) -> CleanupCount;
}

/// What the change of a retention removes right away: that of a channel, or of
/// every channel that follows the category or the server that it is set for
/// (F258, F611). A channel that changes place may take another one.
pub(super) fn cut_by(
    change: &Change,
    target: &ConfigDocument,
    facts: &dyn ServerFacts,
) -> CleanupCount {
    let kept = |own: &NamedOwn| (own.keep_files, own.keep_messages);
    let total = |ids: Vec<ChannelId>| {
        let cuts = ids.into_iter().map(|id| facts.retention_cut(id));
        cuts.fold(CleanupCount::default(), |total, cut| CleanupCount {
            messages: total.messages + cut.messages,
            files: total.files + cut.files,
            bytes: total.bytes + cut.bytes,
        })
    };
    match change {
        Change::UpdateChannel { id, from, to, .. } if kept(&from.own) != kept(&to.own) => {
            facts.retention_cut(*id)
        }
        Change::MoveChannel { id, .. } => facts.retention_cut(*id),
        Change::UpdateCategory { id, from, to, .. } if kept(from) != kept(to) => {
            let mut categories = target.categories().iter();
            let category = categories.find(|category| category.id == Some(*id));
            let channels = category.into_iter().flat_map(|category| &category.channels);
            total(channels.filter_map(|channel| channel.id).collect())
        }
        Change::SetDefaults { from, to }
            if (from.keep_files, from.keep_messages) != (to.keep_files, to.keep_messages) =>
        {
            total(target.retentions().map(|(id, _)| id).collect())
        }
        Change::SetDirectKeep { .. } => facts.direct_cut(),
        _ => CleanupCount::default(),
    }
}

/// Does `change` lose data: a deleted channel or category, or a retention
/// that removes messages or files right away (F258, F367)?
fn loses_data(change: &Change, target: &ConfigDocument, facts: &dyn ServerFacts) -> bool {
    change.is_deletion() || cut_by(change, target, facts) != CleanupCount::default()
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
    /// A list quotes a role that does not exist.
    #[error("aucun rôle ne s'appelle « {0} »")]
    UnknownRole(RoleName),
    /// A list quotes the role of the admins or that of the visitors, which no
    /// list holds (X194, F618).
    #[error(
        "le rôle « {0} » ne se met pas dans une liste : les admins ont toujours le droit, \
         [] veut dire « admins seulement »"
    )]
    NeverListed(RoleName),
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
        facts: &dyn ServerFacts,
    ) -> Result<Self, PlanError> {
        check_ids(current, target)?;
        if target.admins().is_empty() && !current.admins().is_empty() {
            return Err(PlanError::LastAdminRemoved);
        }
        check_roles(target, facts)?;
        let changes = diff(current, target);
        check_types(&changes)?;
        let lines = changes
            .iter()
            .map(|change| describe(change, target, facts))
            .collect();
        let losses = changes
            .iter()
            .map(|change| loses_data(change, target, facts))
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

/// The lists only quote roles that may be in one.
pub(crate) fn check_roles(
    target: &ConfigDocument,
    facts: &dyn ServerFacts,
) -> Result<(), PlanError> {
    for name in target.listed_roles() {
        match facts.role_kind(name) {
            Some(RoleKind::Everyone | RoleKind::Custom) => {}
            Some(RoleKind::Admin | RoleKind::Visitor) => {
                return Err(PlanError::NeverListed(name.clone()));
            }
            None => return Err(PlanError::UnknownRole(name.clone())),
        }
    }
    Ok(())
}

/// No existing channel changes type.
fn check_types(changes: &[Change]) -> Result<(), PlanError> {
    for change in changes {
        if let Change::UpdateChannel { id, from, to, .. } = change
            && from.channel_type != to.channel_type
        {
            return Err(PlanError::ChannelTypeChanged(*id));
        }
    }
    Ok(())
}
