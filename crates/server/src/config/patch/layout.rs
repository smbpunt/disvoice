//! Patching of the layout: channel and category blocks are
//! removed, modified then put back, with their comments.
//!
//! The blocks that move are first taken out of the file; the others are
//! already in the right relative order. Putting the extracted blocks back by
//! increasing position then gives the order of the target document.

use std::collections::HashMap;

use disvoice_protocol::{CategoryId, CategoryName, ChannelId, ChannelName, Position};
use toml_edit::{ArrayOfTables, Item, Table, Value};

use super::super::diff::{Change, Parent};
use super::super::document::{ChannelEntry, ChannelSettings, NamedOwn};
use super::super::render::{
    Style, category_table, change_channel_settings, change_own, channel_table, comments,
    prepend_id, set_field,
};
use super::super::vocabulary as word;
use super::{PatchError, table_id, tables_mut, tables_or_new};

/// Layout changes, sorted by kind.
#[derive(Default)]
pub(super) struct LayoutChanges<'a> {
    category_creates: Vec<(
        Option<CategoryId>,
        (&'a CategoryName, &'a NamedOwn),
        Position,
    )>,
    category_updates: Vec<(CategoryId, (&'a NamedOwn, &'a NamedOwn))>,
    category_renames: Vec<(CategoryId, &'a CategoryName)>,
    category_moves: Vec<(CategoryId, Position)>,
    category_deletes: Vec<CategoryId>,
    channel_creates: Vec<(&'a ChannelEntry, Parent, Position)>,
    channel_renames: Vec<(ChannelId, &'a ChannelName)>,
    channel_updates: Vec<(ChannelId, (&'a ChannelSettings, &'a ChannelSettings))>,
    channel_moves: Vec<(ChannelId, Parent, Position)>,
    channel_deletes: Vec<ChannelId>,
}

/// Block to put back in a container.
struct Placement {
    parent: Parent,
    position: Position,
    table: Table,
}

impl<'a> LayoutChanges<'a> {
    /// Sorts a change; those of settings are ignored.
    pub(super) fn add(&mut self, change: &'a Change) {
        match change {
            Change::CreateCategory {
                id,
                name,
                own,
                position,
            } => self.category_creates.push((*id, (name, own), *position)),
            Change::UpdateCategory { id, from, to, .. } => {
                self.category_updates.push((*id, (from, to)));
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
            Change::UpdateChannel { id, from, to, .. } => {
                self.channel_updates.push((*id, (from, to)));
            }
            Change::MoveChannel {
                id,
                parent,
                position,
                ..
            } => self.channel_moves.push((*id, *parent, *position)),
            Change::DeleteChannel { id, .. } => self.channel_deletes.push(*id),
            Change::RenameServer { .. }
            | Change::Role(_)
            | Change::SetMaxUsers { .. }
            | Change::SetDefaults { .. }
            | Change::SetVideoLimits { .. }
            | Change::SetPriorityAttenuation { .. }
            | Change::SetStorageLimits { .. }
            | Change::SetGifLibrary { .. }
            | Change::SetProfileFeatures { .. }
            | Change::SetDirectFeatures { .. }
            | Change::SetDirectKeep { .. }
            | Change::SetServerPhoto { .. }
            | Change::SetLinkPreviews { .. }
            | Change::SetLinkPreviewDomains { .. }
            | Change::SetPlayback { .. }
            | Change::SetCompanionKey { .. }
            | Change::SetNetwork(_)
            | Change::AddAdmin(_)
            | Change::RemoveAdmin(_)
            | Change::Ban(_)
            | Change::Unban(_) => {}
        }
    }

    /// Applies the sorted changes to the file.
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
        for (id, (from, to)) in &self.channel_updates {
            let table = find_channel(root, &mut moving, *id)?;
            change_channel_settings(table, (from, to), Style::Commented);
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
            && self.category_updates.is_empty()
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
        for (id, change) in &self.category_updates {
            let table = categories
                .iter_mut()
                .find(|table| table_id(table) == Some(id.get()))
                .ok_or(PatchError::MissingCategory(*id))?;
            change_own(table, *change, Style::Commented);
        }
        for (id, (name, own), position) in &self.category_creates {
            let adopted = id.and_then(|id| adopt(categories, name.as_str(), id.get()));
            let table =
                adopted.unwrap_or_else(|| category_table(*id, (name, own), Style::Commented));
            placed.push((*position, table));
        }
        insert_sorted(categories, placed);
        Ok(())
    }
}

/// Puts back moved and created channels, container by container.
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

/// Block of a created channel: the block without identifier of the same name if there is
/// one (the server writes the identifier there), otherwise a new commented block.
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

/// Takes out the block without identifier named `name` and gives it `id`.
fn adopt(list: &mut ArrayOfTables, name: &str, id: u64) -> Option<Table> {
    let index = list.iter().position(|table| {
        table_id(table).is_none() && table.get(word::NAME).and_then(Item::as_str) == Some(name)
    })?;
    let mut table = list.remove(index);
    prepend_id(&mut table, id);
    Some(table)
}

/// List of the channels of a container, created if needed.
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

/// All the channel lists of the file.
pub(super) fn channel_lists(root: &mut Table) -> Vec<&mut ArrayOfTables> {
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

/// Takes the block of a channel out of the file.
fn take_channel(root: &mut Table, id: ChannelId) -> Option<Table> {
    channel_lists(root)
        .into_iter()
        .find_map(|list| take(list, id.get()))
}

/// Block of a channel, in the file or among the extracted blocks.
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

/// Takes out the block that carries this identifier.
pub(super) fn take(list: &mut ArrayOfTables, id: u64) -> Option<Table> {
    let index = list.iter().position(|table| table_id(table) == Some(id))?;
    Some(list.remove(index))
}

/// Puts blocks back at their target position, by increasing position.
pub(super) fn insert_sorted(list: &mut ArrayOfTables, mut placed: Vec<(Position, Table)>) {
    placed.sort_by_key(|(position, _)| *position);
    for (position, table) in placed {
        let index = usize::try_from(position.0)
            .unwrap_or(usize::MAX)
            .min(list.len());
        list.insert(index, table);
    }
}
