//! Layout rules (F10, F11, F13, F26), in pure logic: from
//! the current layout and a requested change, computes the
//! writes to do. Positions stay contiguous (0, 1, 2…) in each
//! sibling group.

use disvoice_protocol::{CategoryId, CategoryName, ChannelId, ChannelName, ChannelType, Position};

use crate::channel_settings::DefaultSettings;
use crate::server_info::{Layout, StoredCategory, StoredChannel};

mod edit;
mod seen;
mod settings;

pub(crate) use edit::LayoutEdit;
use settings::{reset_every, reset_setting, set_setting};

/// Refused change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LayoutError {
    /// Unknown channel or category.
    #[error("channel or category not found")]
    NotFound,
    /// Deletion of a category that holds a channel the requester does not see
    /// (F599).
    #[error("the category holds a hidden channel")]
    HoldsHidden,
    /// Something that would show a channel to roles that do not see it, for
    /// someone who is not an admin (F599).
    #[error("a channel would open to more roles")]
    WouldOpen,
    /// Creation where the requester would not see what they create (F599).
    #[error("what is created would be hidden from its creator")]
    WouldBeHidden,
    /// Setting of the voice for a text channel.
    #[error("no such setting in a text channel")]
    NotVoice,
    /// Setting of the server given back: nothing is above it.
    #[error("the server follows nothing")]
    NothingAbove,
    /// List with the role of the admins or of the visitors (X194, F618).
    #[error("a role that is never in a list")]
    NeverListed,
}

/// Write to do on the database, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// Inserts a category.
    InsertCategory {
        name: CategoryName,
        position: Position,
    },
    /// Inserts a channel.
    InsertChannel {
        category_id: Option<CategoryId>,
        name: ChannelName,
        channel_type: ChannelType,
        position: Position,
    },
    /// Stores these modified categories (name, position, settings).
    SaveCategories(Vec<StoredCategory>),
    /// Stores these modified channels (name, category, position, settings).
    SaveChannels(Vec<StoredChannel>),
    /// Stores the settings of the server.
    SaveDefaults(Box<DefaultSettings>),
    /// Deletes an empty category.
    DeleteCategory(CategoryId),
    /// Deletes a channel and its history.
    DeleteChannel(ChannelId),
}

/// Writes that apply `edit` to `layout`. What is created follows every setting of
/// its place, and so does what moves but for its own (F611, F613).
pub(crate) fn plan(layout: &Layout, edit: LayoutEdit) -> Result<Vec<Step>, LayoutError> {
    match edit {
        LayoutEdit::CreateCategory { name } => Ok(vec![Step::InsertCategory {
            name,
            position: position_of(layout.categories.len()),
        }]),
        LayoutEdit::RenameCategory { category_id, name } => {
            rename_category(layout, category_id, name)
        }
        LayoutEdit::MoveCategory {
            category_id,
            position,
        } => move_category(layout, category_id, position),
        LayoutEdit::DeleteCategory { category_id } => delete_category(layout, category_id),
        LayoutEdit::CreateChannel {
            category_id,
            name,
            channel_type,
        } => create_channel(layout, category_id, name, channel_type),
        LayoutEdit::RenameChannel { channel_id, name } => rename_channel(layout, channel_id, name),
        LayoutEdit::MoveChannel {
            channel_id,
            category_id,
            position,
        } => move_channel(layout, channel_id, category_id, position),
        LayoutEdit::DeleteChannel { channel_id } => delete_channel(layout, channel_id),
        LayoutEdit::SetSetting { scope, value } => set_setting(layout, scope, value),
        LayoutEdit::ResetSetting { scope, key } => reset_setting(layout, scope, key),
        LayoutEdit::ResetSettings { scope } => reset_every(layout, scope),
    }
}

/// Inserts `item` at `target` in `siblings`, bounded to the end of the list.
pub(crate) fn insert_at<T>(mut siblings: Vec<T>, item: T, target: Position) -> Vec<T> {
    let index = usize::try_from(target.0)
        .unwrap_or(usize::MAX)
        .min(siblings.len());
    siblings.insert(index, item);
    siblings
}

fn position_of(index: usize) -> Position {
    Position(u32::try_from(index).unwrap_or(u32::MAX))
}

fn find_category(layout: &Layout, id: CategoryId) -> Result<&StoredCategory, LayoutError> {
    layout
        .categories
        .iter()
        .find(|category| category.id == id)
        .ok_or(LayoutError::NotFound)
}

fn find_channel(layout: &Layout, id: ChannelId) -> Result<&StoredChannel, LayoutError> {
    layout
        .channels
        .iter()
        .find(|channel| channel.id == id)
        .ok_or(LayoutError::NotFound)
}

fn check_category(layout: &Layout, id: Option<CategoryId>) -> Result<(), LayoutError> {
    match id {
        Some(id) => find_category(layout, id).map(|_| ()),
        None => Ok(()),
    }
}

/// Channels of a category (or outside any category), in order, except `except`.
fn siblings(
    layout: &Layout,
    category: Option<CategoryId>,
    except: Option<ChannelId>,
) -> Vec<StoredChannel> {
    layout
        .channels
        .iter()
        .filter(|channel| channel.category_id == category && Some(channel.id) != except)
        .cloned()
        .collect()
}

/// Numbers the channels in the given order under `category`; returns only
/// those that change.
fn renumber_channels(
    order: Vec<StoredChannel>,
    category: Option<CategoryId>,
) -> Vec<StoredChannel> {
    order
        .into_iter()
        .enumerate()
        .filter_map(|(index, channel)| {
            let placed = StoredChannel {
                category_id: category,
                position: position_of(index),
                ..channel.clone()
            };
            (placed != channel).then_some(placed)
        })
        .collect()
}

/// Numbers the categories in the given order; returns only those that change.
fn renumber_categories(order: Vec<StoredCategory>) -> Vec<StoredCategory> {
    order
        .into_iter()
        .enumerate()
        .filter_map(|(index, category)| {
            let placed = StoredCategory {
                position: position_of(index),
                ..category.clone()
            };
            (placed != category).then_some(placed)
        })
        .collect()
}

fn other_categories(layout: &Layout, except: CategoryId) -> Vec<StoredCategory> {
    layout
        .categories
        .iter()
        .filter(|category| category.id != except)
        .cloned()
        .collect()
}

fn rename_category(
    layout: &Layout,
    id: CategoryId,
    name: CategoryName,
) -> Result<Vec<Step>, LayoutError> {
    let category = StoredCategory {
        name,
        ..find_category(layout, id)?.clone()
    };
    Ok(vec![Step::SaveCategories(vec![category])])
}

/// Stores channel `id` modified by `change`.
fn update_channel(
    layout: &Layout,
    id: ChannelId,
    change: impl FnOnce(StoredChannel) -> StoredChannel,
) -> Result<Vec<Step>, LayoutError> {
    let channel = change(find_channel(layout, id)?.clone());
    Ok(vec![Step::SaveChannels(vec![channel])])
}

fn rename_channel(
    layout: &Layout,
    id: ChannelId,
    name: ChannelName,
) -> Result<Vec<Step>, LayoutError> {
    update_channel(layout, id, |channel| StoredChannel { name, ..channel })
}

fn move_category(
    layout: &Layout,
    id: CategoryId,
    target: Position,
) -> Result<Vec<Step>, LayoutError> {
    let moved = find_category(layout, id)?.clone();
    let order = insert_at(other_categories(layout, id), moved, target);
    Ok(vec![Step::SaveCategories(renumber_categories(order))])
}

fn delete_category(layout: &Layout, id: CategoryId) -> Result<Vec<Step>, LayoutError> {
    find_category(layout, id)?;
    let mut orphans = siblings(layout, None, None);
    orphans.extend(siblings(layout, Some(id), None));
    Ok(vec![
        Step::SaveChannels(renumber_channels(orphans, None)),
        Step::DeleteCategory(id),
        Step::SaveCategories(renumber_categories(other_categories(layout, id))),
    ])
}

fn create_channel(
    layout: &Layout,
    category_id: Option<CategoryId>,
    name: ChannelName,
    channel_type: ChannelType,
) -> Result<Vec<Step>, LayoutError> {
    check_category(layout, category_id)?;
    Ok(vec![Step::InsertChannel {
        category_id,
        name,
        channel_type,
        position: position_of(siblings(layout, category_id, None).len()),
    }])
}

fn move_channel(
    layout: &Layout,
    id: ChannelId,
    destination: Option<CategoryId>,
    target: Position,
) -> Result<Vec<Step>, LayoutError> {
    let moved = find_channel(layout, id)?.clone();
    check_category(layout, destination)?;
    let source = moved.category_id;
    let order = insert_at(siblings(layout, destination, Some(id)), moved, target);
    let mut changed = renumber_channels(order, destination);
    if source != destination {
        changed.extend(renumber_channels(
            siblings(layout, source, Some(id)),
            source,
        ));
    }
    Ok(vec![Step::SaveChannels(changed)])
}

fn delete_channel(layout: &Layout, id: ChannelId) -> Result<Vec<Step>, LayoutError> {
    let category = find_channel(layout, id)?.category_id;
    let remaining = siblings(layout, category, Some(id));
    Ok(vec![
        Step::DeleteChannel(id),
        Step::SaveChannels(renumber_channels(remaining, category)),
    ])
}

#[cfg(test)]
mod tests;
