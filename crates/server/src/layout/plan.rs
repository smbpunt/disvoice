//! Règles de la disposition (F10, F11, F13, F26), en logique pure : à partir
//! de la disposition courante et d'une modification demandée, calcule les
//! écritures à faire. Les positions restent contiguës (0, 1, 2…) dans chaque
//! fratrie.

use disvoice_protocol::{
    Bitrate, CategoryId, CategoryInfo, CategoryName, ChannelAudience, ChannelFormatting, ChannelId,
    ChannelInfo, ChannelKind, ChannelName, ChannelType, ErrorCode, HistoryMode, Position,
    SharePolicy,
};

use crate::server_info::Layout;

mod kind;

use kind::{new_channel_kind, with_bitrate, with_share};

/// Modification de la disposition demandée par un admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LayoutEdit {
    /// Nouvelle catégorie en dernière position.
    CreateCategory { name: CategoryName },
    /// Nouveau nom de catégorie.
    RenameCategory {
        category_id: CategoryId,
        name: CategoryName,
    },
    /// Nouvelle position de catégorie, bornée au nombre de catégories.
    MoveCategory {
        category_id: CategoryId,
        position: Position,
    },
    /// Suppression d'une catégorie ; ses canaux passent hors catégorie.
    DeleteCategory { category_id: CategoryId },
    /// Nouveau canal en dernière position de sa catégorie.
    CreateChannel {
        category_id: Option<CategoryId>,
        name: ChannelName,
        channel_type: ChannelType,
    },
    /// Nouveau nom de canal.
    RenameChannel {
        channel_id: ChannelId,
        name: ChannelName,
    },
    /// Déplacement d'un canal, éventuellement vers une autre catégorie.
    MoveChannel {
        channel_id: ChannelId,
        category_id: Option<CategoryId>,
        position: Position,
    },
    /// Suppression d'un canal (et de son historique).
    DeleteChannel { channel_id: ChannelId },
    /// Nouveau débit d'un canal vocal.
    SetChannelBitrate {
        channel_id: ChannelId,
        bitrate: Bitrate,
    },
    /// Nouvel historique d'un canal (F53, F57).
    SetChannelHistory {
        channel_id: ChannelId,
        history: HistoryMode,
    },
    /// Nouvel accès d'un canal (F73).
    SetChannelAudience {
        channel_id: ChannelId,
        audience: ChannelAudience,
    },
    /// Nouveau droit de partager d'un canal vocal (F119).
    SetChannelShare {
        channel_id: ChannelId,
        share: SharePolicy,
    },
    /// Nouvelle mise en forme du chat d'un canal (F199).
    SetChannelFormatting {
        channel_id: ChannelId,
        formatting: ChannelFormatting,
    },
}

/// Modification refusée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LayoutError {
    /// Canal ou catégorie inconnu.
    #[error("canal ou catégorie introuvable")]
    NotFound,
    /// Débit ou droit de partager demandé pour un canal texte.
    #[error("le canal n'est pas vocal")]
    NotVoice,
}

impl From<LayoutError> for ErrorCode {
    fn from(error: LayoutError) -> Self {
        match error {
            LayoutError::NotFound => ErrorCode::NotFound,
            LayoutError::NotVoice => ErrorCode::InvalidState,
        }
    }
}

/// Écriture à faire en base, dans l'ordre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// Insère une catégorie.
    InsertCategory {
        name: CategoryName,
        position: Position,
    },
    /// Insère un canal.
    InsertChannel {
        category_id: Option<CategoryId>,
        name: ChannelName,
        kind: ChannelKind,
        position: Position,
    },
    /// Enregistre ces catégories modifiées (nom, position).
    SaveCategories(Vec<CategoryInfo>),
    /// Enregistre ces canaux modifiés (nom, nature, catégorie, position).
    SaveChannels(Vec<ChannelInfo>),
    /// Supprime une catégorie vide.
    DeleteCategory(CategoryId),
    /// Supprime un canal et son historique.
    DeleteChannel(ChannelId),
}

/// Écritures qui appliquent `edit` à `layout`. Un nouveau canal vocal prend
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
        } => set_bitrate(layout, channel_id, bitrate),
        LayoutEdit::SetChannelHistory {
            channel_id,
            history,
        } => update_channel(layout, channel_id, |channel| ChannelInfo {
            history,
            ..channel
        }),
        LayoutEdit::SetChannelAudience {
            channel_id,
            audience,
        } => update_channel(layout, channel_id, |channel| ChannelInfo {
            audience,
            ..channel
        }),
        LayoutEdit::SetChannelShare { channel_id, share } => set_share(layout, channel_id, share),
        LayoutEdit::SetChannelFormatting {
            channel_id,
            formatting,
        } => update_channel(layout, channel_id, |channel| ChannelInfo {
            formatting,
            ..channel
        }),
    }
}

/// Insère `item` à `target` dans `siblings`, borné à la fin de la liste.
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

/// Canaux d'une catégorie (ou hors catégorie), dans l'ordre, sauf `except`.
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

/// Numérote les canaux dans l'ordre donné sous `category` ; ne rend que
/// ceux qui changent.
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

/// Numérote les catégories dans l'ordre donné ; ne rend que celles qui changent.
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

/// Enregistre le canal `id` modifié par `change`.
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

fn set_bitrate(layout: &Layout, id: ChannelId, bitrate: Bitrate) -> Result<Vec<Step>, LayoutError> {
    let channel = find_channel(layout, id)?;
    let channel = ChannelInfo {
        kind: with_bitrate(channel.kind, bitrate)?,
        ..channel.clone()
    };
    Ok(vec![Step::SaveChannels(vec![channel])])
}

fn set_share(layout: &Layout, id: ChannelId, share: SharePolicy) -> Result<Vec<Step>, LayoutError> {
    let channel = find_channel(layout, id)?;
    let channel = ChannelInfo {
        kind: with_share(channel.kind, share)?,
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
