//! Layout rules (F10, F11, F13, F26), in pure logic: from
//! the current layout and a requested change, computes the
//! writes to do. Positions stay contiguous (0, 1, 2…) in each
//! sibling group.

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryInfo, CategoryName, ChannelAudience, ChannelFormatting, ChannelId,
    ChannelInfo, ChannelKind, ChannelName, ChannelType, FilePolicy, HistoryMode, Position,
    Retention, SharePolicy,
};

use crate::server_info::Layout;

mod kind;
use kind::{new_channel_kind, with_bitrate, with_share, with_webcam};

/// Layout change requested by an admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LayoutEdit {
    /// New category in last position.
    CreateCategory { name: CategoryName },
    /// New category name.
    RenameCategory {
        category_id: CategoryId,
        name: CategoryName,
    },
    /// New category position, bounded to the number of categories.
    MoveCategory {
        category_id: CategoryId,
        position: Position,
    },
    /// Deletion of a category; its channels go outside any category.
    DeleteCategory { category_id: CategoryId },
    /// New channel in last position of its category.
    CreateChannel {
        category_id: Option<CategoryId>,
        name: ChannelName,
        channel_type: ChannelType,
    },
    /// New channel name.
    RenameChannel {
        channel_id: ChannelId,
        name: ChannelName,
    },
    /// Move of a channel, possibly to another category.
    MoveChannel {
        channel_id: ChannelId,
        category_id: Option<CategoryId>,
        position: Position,
    },
    /// Deletion of a channel (and of its history).
    DeleteChannel { channel_id: ChannelId },
    /// New bitrate of a voice channel.
    SetChannelBitrate {
        channel_id: ChannelId,
        bitrate: Bitrate,
    },
    /// New history of a channel (F53, F57).
    SetChannelHistory {
        channel_id: ChannelId,
        history: HistoryMode,
    },
    /// New access of a channel (F73).
    SetChannelAudience {
        channel_id: ChannelId,
        audience: ChannelAudience,
    },
    /// New sharing right of a voice channel (F119).
    SetChannelShare {
        channel_id: ChannelId,
        share: SharePolicy,
    },
    /// New right to send a webcam in a voice channel (F469).
    SetChannelWebcam {
        channel_id: ChannelId,
        webcam: SharePolicy,
    },
    /// New chat formatting of a channel (F199).
    SetChannelFormatting {
        channel_id: ChannelId,
        formatting: ChannelFormatting,
    },
    /// Who sends files in a channel (F236).
    SetChannelFiles {
        channel_id: ChannelId,
        files: FilePolicy,
    },
    /// How long a channel keeps its files and its messages (F258).
    SetChannelRetention {
        channel_id: ChannelId,
        keep_files: Retention,
        keep_messages: Retention,
    },
}

/// Refused change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LayoutError {
    /// Unknown channel or category.
    #[error("channel or category not found")]
    NotFound,
    /// Bitrate, or right to share or to send a webcam, requested for a text
    /// channel.
    #[error("the channel is not a voice channel")]
    NotVoice,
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
        kind: ChannelKind,
        position: Position,
    },
    /// Stores these modified categories (name, position).
    SaveCategories(Vec<CategoryInfo>),
    /// Stores these modified channels (name, kind, category, position).
    SaveChannels(Vec<ChannelInfo>),
    /// Deletes an empty category.
    DeleteCategory(CategoryId),
    /// Deletes a channel and its history.
    DeleteChannel(ChannelId),
}

/// Writes that apply `edit` to `layout`. A new voice channel takes
/// `default_bitrate`.
pub(crate) fn plan(
    layout: &Layout,
    edit: LayoutEdit,
    default_bitrate: Bitrate,
) -> Result<Vec<Step>, LayoutError> {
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
        } => create_channel(layout, category_id, name, channel_type, default_bitrate),
        LayoutEdit::RenameChannel { channel_id, name } => rename_channel(layout, channel_id, name),
        LayoutEdit::MoveChannel {
            channel_id,
            category_id,
            position,
        } => move_channel(layout, channel_id, category_id, position),
        LayoutEdit::DeleteChannel { channel_id } => delete_channel(layout, channel_id),
        LayoutEdit::SetChannelBitrate {
            channel_id,
            bitrate,
        } => set_kind(layout, channel_id, |kind| with_bitrate(kind, bitrate)),
        LayoutEdit::SetChannelHistory {
            channel_id,
            history,
        } => update_channel(layout, channel_id, |c| ChannelInfo { history, ..c }),
        LayoutEdit::SetChannelAudience {
            channel_id,
            audience,
        } => update_channel(layout, channel_id, |c| ChannelInfo { audience, ..c }),
        LayoutEdit::SetChannelShare { channel_id, share } => {
            set_kind(layout, channel_id, |kind| with_share(kind, share))
        }
        LayoutEdit::SetChannelWebcam { channel_id, webcam } => {
            set_kind(layout, channel_id, |kind| with_webcam(kind, webcam))
        }
        LayoutEdit::SetChannelFormatting {
            channel_id,
            formatting,
        } => update_channel(layout, channel_id, |c| ChannelInfo { formatting, ..c }),
        LayoutEdit::SetChannelFiles { channel_id, files } => {
            update_channel(layout, channel_id, |c| ChannelInfo { files, ..c })
        }
        LayoutEdit::SetChannelRetention {
            channel_id,
            keep_files,
            keep_messages,
        } => update_channel(layout, channel_id, |c| ChannelInfo {
            keep_files,
            keep_messages,
            ..c
        }),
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

fn find_category(layout: &Layout, id: CategoryId) -> Result<&CategoryInfo, LayoutError> {
    layout
        .categories
        .iter()
        .find(|category| category.id == id)
        .ok_or(LayoutError::NotFound)
}

fn find_channel(layout: &Layout, id: ChannelId) -> Result<&ChannelInfo, LayoutError> {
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
) -> Vec<ChannelInfo> {
    layout
        .channels
        .iter()
        .filter(|channel| channel.category_id == category && Some(channel.id) != except)
        .cloned()
        .collect()
}

/// Numbers the channels in the given order under `category`; returns only
/// those that change.
fn renumber_channels(order: Vec<ChannelInfo>, category: Option<CategoryId>) -> Vec<ChannelInfo> {
    order
        .into_iter()
        .enumerate()
        .filter_map(|(index, channel)| {
            let placed = ChannelInfo {
                category_id: category,
                position: position_of(index),
                ..channel.clone()
            };
            (placed != channel).then_some(placed)
        })
        .collect()
}

/// Numbers the categories in the given order; returns only those that change.
fn renumber_categories(order: Vec<CategoryInfo>) -> Vec<CategoryInfo> {
    order
        .into_iter()
        .enumerate()
        .filter_map(|(index, category)| {
            let placed = CategoryInfo {
                position: position_of(index),
                ..category.clone()
            };
            (placed != category).then_some(placed)
        })
        .collect()
}

fn other_categories(layout: &Layout, except: CategoryId) -> Vec<CategoryInfo> {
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
    let category = CategoryInfo {
        name,
        ..find_category(layout, id)?.clone()
    };
    Ok(vec![Step::SaveCategories(vec![category])])
}

/// Stores channel `id` modified by `change`.
fn update_channel(
    layout: &Layout,
    id: ChannelId,
    change: impl FnOnce(ChannelInfo) -> ChannelInfo,
) -> Result<Vec<Step>, LayoutError> {
    let channel = change(find_channel(layout, id)?.clone());
    Ok(vec![Step::SaveChannels(vec![channel])])
}

fn rename_channel(
    layout: &Layout,
    id: ChannelId,
    name: ChannelName,
) -> Result<Vec<Step>, LayoutError> {
    update_channel(layout, id, |channel| ChannelInfo { name, ..channel })
}

/// Stores channel `id`, its kind modified by `change`.
fn set_kind(
    layout: &Layout,
    id: ChannelId,
    change: impl FnOnce(ChannelKind) -> Result<ChannelKind, LayoutError>,
) -> Result<Vec<Step>, LayoutError> {
    let channel = find_channel(layout, id)?;
    let channel = ChannelInfo {
        kind: change(channel.kind)?,
        ..channel.clone()
    };
    Ok(vec![Step::SaveChannels(vec![channel])])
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
    default_bitrate: Bitrate,
) -> Result<Vec<Step>, LayoutError> {
    check_category(layout, category_id)?;
    Ok(vec![Step::InsertChannel {
        category_id,
        name,
        kind: new_channel_kind(channel_type, default_bitrate),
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
