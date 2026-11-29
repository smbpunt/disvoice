//! Retouche de la disposition : les blocs de canaux et de catégories sont
//! retirés, modifiés puis replacés, avec leurs commentaires.
//!
//! Les blocs qui bougent sont d'abord sortis du fichier ; les autres sont
//! déjà dans le bon ordre relatif. Replacer les blocs sortis par position
//! croissante donne alors l'ordre du document cible.

use std::collections::HashMap;

use disvoice_protocol::{CategoryId, CategoryName, ChannelId, ChannelName, Position};
use toml_edit::{ArrayOfTables, Item, Table, Value};

use super::super::diff::{Change, Parent};
use super::super::document::{ChannelEntry, ChannelSettings};
use super::super::render::{
    Style, apply_channel_settings, category_table, channel_table, comments, prepend_id, set_field,
};
use super::super::vocabulary as word;
use super::{PatchError, table_id, tables_mut, tables_or_new};

/// Changements de disposition, rangés par sorte.
#[derive(Default)]
pub(super) struct LayoutChanges<'a> {
    category_creates: Vec<(Option<CategoryId>, &'a CategoryName, Position)>,
    category_renames: Vec<(CategoryId, &'a CategoryName)>,
    category_moves: Vec<(CategoryId, Position)>,
    category_deletes: Vec<CategoryId>,
    channel_creates: Vec<(&'a ChannelEntry, Parent, Position)>,
    channel_renames: Vec<(ChannelId, &'a ChannelName)>,
    channel_updates: Vec<(ChannelId, &'a ChannelSettings)>,
    channel_moves: Vec<(ChannelId, Parent, Position)>,
    channel_deletes: Vec<ChannelId>,
}

/// Bloc à replacer dans un conteneur.
struct Placement {
    parent: Parent,
    position: Position,
    table: Table,
}

impl<'a> LayoutChanges<'a> {
    /// Range un changement ; ceux de réglage sont ignorés.
    pub(super) fn add(&mut self, change: &'a Change) {
        match change {
            Change::CreateCategory { id, name, position } => {
                self.category_creates.push((*id, name, *position));
            }
            Change::RenameCategory { id, to, .. } => self.category_renames.push((*id, to)),
            Change::MoveCategory { id, position, .. } => {
                self.category_moves.push((*id, *position));
            }
            Change::DeleteCategory { id, .. } => self.category_deletes.push(*id),
            Change::CreateChannel {
                channel,
                parent,
                position,
            } => self.channel_creates.push((channel, *parent, *position)),
            Change::RenameChannel { id, to, .. } => self.channel_renames.push((*id, to)),
            Change::UpdateChannel { id, to, .. } => self.channel_updates.push((*id, to)),
            Change::MoveChannel {
                id,
                parent,
                position,
                ..
            } => self.channel_moves.push((*id, *parent, *position)),
            Change::DeleteChannel { id, .. } => self.channel_deletes.push(*id),
            Change::RenameServer { .. }
            | Change::SetMaxUsers { .. }
            | Change::SetDefaultBitrate { .. }
            | Change::SetShareMaxBitrate { .. }
            | Change::SetNetwork(_)
            | Change::AddAdmin(_)
            | Change::RemoveAdmin(_)
            | Change::Ban(_)
            | Change::Unban(_) => {}
        }
    }

    /// Applique les changements rangés au fichier.
    pub(super) fn apply(self, root: &mut Table) -> Result<(), PatchError> {
        let mut moving = HashMap::new();
        for (id, _, _) in &self.channel_moves {
            let table = take_channel(root, *id).ok_or(PatchError::MissingChannel(*id))?;
            moving.insert(*id, table);
        }
        for id in &self.channel_deletes {
            take_channel(root, *id);
        }
        self.apply_categories(root)?;
        for (id, name) in &self.channel_renames {
            let table = find_channel(root, &mut moving, *id)?;
            let name = Value::from(name.as_str());
            set_field(
                table,
                word::NAME,
                name,
                comments::CHANNEL_NAME,
                Style::Commented,
            );
        }
        for (id, settings) in &self.channel_updates {
            let table = find_channel(root, &mut moving, *id)?;
            apply_channel_settings(table, settings, Style::Commented);
        }
        let mut placements = Vec::new();
        for (id, parent, position) in &self.channel_moves {
            let table = moving.remove(id).ok_or(PatchError::MissingChannel(*id))?;
            placements.push(Placement {
                parent: *parent,
                position: *position,
                table,
            });
        }
        place_channels(root, placements, &self.channel_creates)
    }

    fn apply_categories(&self, root: &mut Table) -> Result<(), PatchError> {
        let untouched = self.category_creates.is_empty()
            && self.category_renames.is_empty()
            && self.category_moves.is_empty()
            && self.category_deletes.is_empty();
        if untouched {
            return Ok(());
        }
        let categories = tables_or_new(root, word::CATEGORIES)?;
        for id in &self.category_deletes {
            take(categories, id.get());
        }
        let mut placed = Vec::new();
        for (id, position) in &self.category_moves {
            let table = take(categories, id.get()).ok_or(PatchError::MissingCategory(*id))?;
            placed.push((*position, table));
        }
        for (id, name) in &self.category_renames {
            let table = categories
                .iter_mut()
                .find(|table| table_id(table) == Some(id.get()))
                .ok_or(PatchError::MissingCategory(*id))?;
            let name = Value::from(name.as_str());
            set_field(
                table,
                word::NAME,
                name,
                comments::CATEGORY_NAME,
                Style::Commented,
            );
        }
        for (id, name, position) in &self.category_creates {
            let adopted = id.and_then(|id| adopt(categories, name.as_str(), id.get()));
            let table = adopted.unwrap_or_else(|| category_table(*id, name, Style::Commented));
            placed.push((*position, table));
        }
        insert_sorted(categories, placed);
        Ok(())
    }
}

/// Replace canaux déplacés et créés, conteneur par conteneur.
fn place_channels(
    root: &mut Table,
    mut placements: Vec<Placement>,
    creates: &[(&ChannelEntry, Parent, Position)],
) -> Result<(), PatchError> {
    let mut parents = Vec::new();
    let all = placements.iter().map(|p| p.parent);
    for parent in all.chain(creates.iter().map(|(_, parent, _)| *parent)) {
        if !parents.contains(&parent) {
            parents.push(parent);
        }
    }
    for parent in parents {
        let list = container(root, parent)?;
        let mut placed: Vec<(Position, Table)> = Vec::new();
        for (channel, _, position) in creates.iter().filter(|(_, p, _)| *p == parent) {
            placed.push((*position, created_channel(list, channel, parent)));
        }
        let (here, others): (Vec<Placement>, Vec<Placement>) =
            placements.into_iter().partition(|p| p.parent == parent);
        placements = others;
        placed.extend(here.into_iter().map(|p| (p.position, p.table)));
        insert_sorted(list, placed);
    }
    Ok(())
}

/// Bloc d'un canal créé : le bloc sans identifiant du même nom s'il y en a
/// un (le serveur y écrit l'identifiant), sinon un bloc neuf commenté.
fn created_channel(list: &mut ArrayOfTables, channel: &ChannelEntry, parent: Parent) -> Table {
    let adopted = channel
        .id
        .and_then(|id| adopt(list, channel.name.as_str(), id.get()));
    adopted.unwrap_or_else(|| {
        let header = match parent {
            Parent::Root => comments::ROOT_CHANNEL,
            Parent::Category(_) | Parent::NewCategory(_) => comments::CATEGORY_CHANNEL,
        };
        channel_table(channel, Style::Commented, header)
    })
}

/// Sort le bloc sans identifiant nommé `name` et lui donne `id`.
fn adopt(list: &mut ArrayOfTables, name: &str, id: u64) -> Option<Table> {
    let index = list.iter().position(|table| {
        table_id(table).is_none() && table.get(word::NAME).and_then(Item::as_str) == Some(name)
    })?;
    let mut table = list.remove(index);
    prepend_id(&mut table, id);
    Some(table)
}

/// Liste des canaux d'un conteneur, créée au besoin.
fn container(root: &mut Table, parent: Parent) -> Result<&mut ArrayOfTables, PatchError> {
    let category = match parent {
        Parent::Root => return tables_or_new(root, word::CHANNELS),
        Parent::Category(id) => tables_or_new(root, word::CATEGORIES)?
            .iter_mut()
            .find(|table| table_id(table) == Some(id.get()))
            .ok_or(PatchError::MissingCategory(id))?,
        Parent::NewCategory(position) => tables_or_new(root, word::CATEGORIES)?
            .get_mut(usize::try_from(position.0).unwrap_or(usize::MAX))
            .ok_or(PatchError::MissingNewCategory(position.0))?,
    };
    tables_or_new(category, word::CHANNELS)
}

/// Toutes les listes de canaux du fichier.
fn channel_lists(root: &mut Table) -> Vec<&mut ArrayOfTables> {
    let mut lists = Vec::new();
    for (key, item) in root.iter_mut() {
        let Some(array) = item.as_array_of_tables_mut() else {
            continue;
        };
        if key == word::CHANNELS {
            lists.push(array);
        } else if key == word::CATEGORIES {
            let nested = array
                .iter_mut()
                .filter_map(|category| tables_mut(category, word::CHANNELS).ok().flatten());
            lists.extend(nested);
        }
    }
    lists
}

/// Sort le bloc d'un canal du fichier.
fn take_channel(root: &mut Table, id: ChannelId) -> Option<Table> {
    channel_lists(root)
        .into_iter()
        .find_map(|list| take(list, id.get()))
}

/// Bloc d'un canal, dans le fichier ou parmi les blocs sortis.
fn find_channel<'t>(
    root: &'t mut Table,
    moving: &'t mut HashMap<ChannelId, Table>,
    id: ChannelId,
) -> Result<&'t mut Table, PatchError> {
    if let Some(table) = moving.get_mut(&id) {
        return Ok(table);
    }
    channel_lists(root)
        .into_iter()
        .find_map(|list| {
            list.iter_mut()
                .find(|table| table_id(table) == Some(id.get()))
        })
        .ok_or(PatchError::MissingChannel(id))
}

/// Sort le bloc qui porte cet identifiant.
fn take(list: &mut ArrayOfTables, id: u64) -> Option<Table> {
    let index = list.iter().position(|table| table_id(table) == Some(id))?;
    Some(list.remove(index))
}

/// Replace des blocs à leur position cible, par position croissante.
fn insert_sorted(list: &mut ArrayOfTables, mut placed: Vec<(Position, Table)>) {
    placed.sort_by_key(|(position, _)| *position);
    for (position, table) in placed {
        let index = usize::try_from(position.0)
            .unwrap_or(usize::MAX)
            .min(list.len());
        list.insert(index, table);
    }
}
