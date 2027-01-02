//! Which changes of the configuration file are really to be applied, when the
//! file is late on the server because it cannot be written (F629).

use disvoice_protocol::{CategoryId, ChannelId};

use super::identity::Ids;
use crate::config::{Change, ConfigDocument, Element, Parent, RoleChange, locate};
use crate::provisioning::InvalidConfig;

/// Sorts out the changes of a file.
///
/// A block removed deletes its element, unless the file never showed its
/// identifier: a block renamed then looks the same as one removed, and a history
/// is not deleted on a guess.
///
/// A client may have deleted the element of a block that is still in the file.
/// Its identifier then says nothing any more: the database may have given it to
/// another channel.
pub(super) struct Sieve<'a> {
    /// Text of the file, to locate what is refused.
    pub(super) text: &'a str,
    /// Identifiers that the file never showed.
    pub(super) unwritten: &'a Ids,
    /// Those of elements deleted from a client.
    pub(super) gone: &'a Ids,
}

/// What is left of the changes.
#[derive(Debug, Default)]
pub(super) struct Sifted {
    pub(super) changes: Vec<Change>,
    pub(super) kept: Kept,
}

/// What stays on the server though its block was removed.
#[derive(Debug, Default)]
pub(super) struct Kept {
    pub(super) ids: Ids,
    /// In words.
    pub(super) names: Vec<String>,
}

impl Sieve<'_> {
    /// Those of `changes` to apply to `state`, where `file` has the blocks that
    /// it says. Refused if one is about an element that a client deleted.
    pub(super) fn sift(
        &self,
        changes: Vec<Change>,
        file: &ConfigDocument,
        state: &ConfigDocument,
    ) -> Result<Sifted, InvalidConfig> {
        let mut sifted = Sifted::default();
        for change in changes {
            self.check(&change)?;
            if self.is_applied(&change, state, &mut sifted) {
                sifted.changes.push(change);
            }
        }
        self.check_creations(&sifted.changes, file, state)?;
        Ok(sifted)
    }

    /// Is `change` to be applied? The channels go before their category.
    fn is_applied(&self, change: &Change, state: &ConfigDocument, sifted: &mut Sifted) -> bool {
        match change {
            // Recognized in the database: already done.
            Change::CreateChannel { channel, .. } => channel.id.is_none(),
            Change::CreateCategory { id, .. } => id.is_none(),
            Change::Role(RoleChange::Create { role, .. }) => role.id.is_none(),
            Change::DeleteChannel { id, name } => {
                if self.gone.channels.contains(id) {
                    return false;
                }
                let keep = self.unwritten.channels.contains(id);
                if keep {
                    sifted.kept.ids.channels.insert(*id);
                    let kept = format!("channel « {name} » ({id})");
                    sifted.kept.names.push(kept);
                }
                !keep
            }
            Change::DeleteCategory { id, name } => {
                if self.gone.categories.contains(id) {
                    return false;
                }
                let mut categories = state.categories().iter();
                let category = categories.find(|category| category.id == Some(*id));
                let mut inside = category.iter().flat_map(|category| &category.channels);
                let keep = self.unwritten.categories.contains(id)
                    || inside.any(|channel| {
                        let kept = &sifted.kept.ids.channels;
                        channel.id.is_some_and(|id| kept.contains(&id))
                    });
                if keep {
                    sifted.kept.ids.categories.insert(*id);
                    let kept = format!("category « {name} » ({id})");
                    sifted.kept.names.push(kept);
                }
                !keep
            }
            Change::Role(RoleChange::Delete { id, name }) => {
                if self.gone.roles.contains(id) {
                    return false;
                }
                let keep = self.unwritten.roles.contains(id);
                if keep {
                    sifted.kept.ids.roles.insert(*id);
                    sifted.kept.names.push(format!("role « {name} » ({id})"));
                }
                !keep
            }
            _ => true,
        }
    }

    /// Refuses a change of an element that a client deleted.
    fn check(&self, change: &Change) -> Result<(), InvalidConfig> {
        let (channel, parent) = match change {
            Change::RenameChannel { id, .. } | Change::UpdateChannel { id, .. } => {
                (Some(*id), None)
            }
            Change::MoveChannel { id, parent, .. } => (Some(*id), Some(*parent)),
            Change::CreateChannel { parent, .. } => (None, Some(*parent)),
            Change::RenameCategory { id, .. }
            | Change::UpdateCategory { id, .. }
            | Change::MoveCategory { id, .. } => (None, Some(Parent::Category(*id))),
            _ => (None, None),
        };
        if let Some(id) = channel.filter(|id| self.gone.channels.contains(id)) {
            return Err(self.deleted_channel(id));
        }
        match parent {
            Some(Parent::Category(id)) if self.gone.categories.contains(&id) => {
                Err(self.deleted_category(id))
            }
            Some(Parent::Root | Parent::Category(_) | Parent::NewCategory(_)) | None => Ok(()),
        }
    }

    /// Refuses to create anything as long as `file` has the block of an element
    /// that a client deleted, if the new one could receive its identifier.
    fn check_creations(
        &self,
        changes: &[Change],
        file: &ConfigDocument,
        state: &ConfigDocument,
    ) -> Result<(), InvalidConfig> {
        let free = self.gone.among(&Ids::of(file)).without(&Ids::of(state));
        let creates = |is_one: fn(&Change) -> bool| changes.iter().any(is_one);
        if let Some(id) = free.channels.first()
            && creates(|change| matches!(change, Change::CreateChannel { .. }))
        {
            return Err(self.deleted_channel(*id));
        }
        if let Some(id) = free.categories.first()
            && creates(|change| matches!(change, Change::CreateCategory { .. }))
        {
            return Err(self.deleted_category(*id));
        }
        Ok(())
    }

    fn deleted_channel(&self, id: ChannelId) -> InvalidConfig {
        self.deleted(&Element::Channel(id), &format!("le canal {id}"))
    }

    fn deleted_category(&self, id: CategoryId) -> InvalidConfig {
        self.deleted(&Element::Category(id), &format!("la catégorie {id}"))
    }

    fn deleted(&self, element: &Element, what: &str) -> InvalidConfig {
        let location = locate(self.text, element, 0);
        InvalidConfig {
            line: location.and_then(|location| u32::try_from(location.line).ok()),
            message: format!(
                "{what} a été supprimé depuis un client : retirer son bloc du fichier"
            ),
        }
    }
}

#[cfg(test)]
mod tests;
