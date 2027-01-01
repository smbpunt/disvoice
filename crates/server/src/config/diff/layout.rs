//! Layout difference: categories and channels, recognized by their
//! identifier (F77). A renaming keeps the identifier; an element absent
//! from the target is deleted (F83).

use std::collections::{HashMap, HashSet};

use disvoice_protocol::{CategoryId, ChannelId, Position};

use super::super::document::{CategoryEntry, ChannelEntry, ConfigDocument};
use super::{Change, Parent};

/// Channel of the starting document and its location.
struct OldChannel<'a> {
    parent: Option<CategoryId>,
    index: usize,
    entry: &'a ChannelEntry,
}

/// Element that stayed in the same container: candidate not to move.
struct Kept<T> {
    index: usize,
    old_index: usize,
    item: T,
}

/// Layout changes, deletions last.
pub(super) fn diff_layout(before: &ConfigDocument, after: &ConfigDocument) -> Vec<Change> {
    let mut changes = categories(before.categories(), after.categories());
    let old = old_channels(before);
    let mut containers = vec![(Parent::Root, after.channels())];
    containers.extend(
        after
            .categories()
            .iter()
            .enumerate()
            .map(|(index, category)| {
                let parent = category
                    .id
                    .map_or(Parent::NewCategory(position(index)), Parent::Category);
                (parent, category.channels.as_slice())
            }),
    );
    let mut present = HashSet::new();
    for (parent, channels) in containers {
        present.extend(channels.iter().filter_map(|channel| channel.id));
        changes.extend(channels_in(parent, channels, &old));
    }
    let mut deleted: Vec<_> = old
        .iter()
        .filter(|(id, _)| !present.contains(*id))
        .collect();
    deleted.sort_by_key(|(id, _)| **id);
    changes.extend(deleted.into_iter().map(|(id, old)| Change::DeleteChannel {
        id: *id,
        name: old.entry.name.clone(),
    }));
    let kept: HashSet<_> = after.categories().iter().filter_map(|c| c.id).collect();
    changes.extend(
        before
            .categories()
            .iter()
            .filter_map(|category| category.id.map(|id| (id, category)))
            .filter(|(id, _)| !kept.contains(id))
            .map(|(id, category)| Change::DeleteCategory {
                id,
                name: category.name.clone(),
            }),
    );
    changes
}

/// Creations, renamings, modifications and moves of categories.
fn categories(before: &[CategoryEntry], after: &[CategoryEntry]) -> Vec<Change> {
    let old: HashMap<CategoryId, (usize, &CategoryEntry)> = before
        .iter()
        .enumerate()
        .filter_map(|(index, category)| category.id.map(|id| (id, (index, category))))
        .collect();
    let mut changes = Vec::new();
    let mut kept = Vec::new();
    for (index, category) in after.iter().enumerate() {
        let known = category
            .id
            .and_then(|id| old.get(&id).map(|found| (id, found)));
        let Some((id, (old_index, old_category))) = known else {
            changes.push(Change::CreateCategory {
                id: category.id,
                name: category.name.clone(),
                own: category.own.clone(),
                position: position(index),
            });
            continue;
        };
        if old_category.name != category.name {
            changes.push(Change::RenameCategory {
                id,
                from: old_category.name.clone(),
                to: category.name.clone(),
            });
        }
        if old_category.own != category.own {
            changes.push(Change::UpdateCategory {
                id,
                name: category.name.clone(),
                from: old_category.own.clone(),
                to: category.own.clone(),
            });
        }
        kept.push(Kept {
            index,
            old_index: *old_index,
            item: (id, category),
        });
    }
    changes.extend(
        moved(kept).map(|(index, (id, category))| Change::MoveCategory {
            id,
            name: category.name.clone(),
            position: position(index),
        }),
    );
    changes
}

/// Channels of the starting document that have an identifier.
fn old_channels(before: &ConfigDocument) -> HashMap<ChannelId, OldChannel<'_>> {
    let mut old = HashMap::new();
    collect_channels(&mut old, None, before.channels());
    for category in before.categories() {
        if let Some(id) = category.id {
            collect_channels(&mut old, Some(id), &category.channels);
        }
    }
    old
}

fn collect_channels<'a>(
    old: &mut HashMap<ChannelId, OldChannel<'a>>,
    parent: Option<CategoryId>,
    channels: &'a [ChannelEntry],
) {
    for (index, entry) in channels.iter().enumerate() {
        if let Some(id) = entry.id {
            old.insert(
                id,
                OldChannel {
                    parent,
                    index,
                    entry,
                },
            );
        }
    }
}

/// Creations, renamings, modifications and moves of the channels of a
/// target container.
fn channels_in(
    parent: Parent,
    channels: &[ChannelEntry],
    old: &HashMap<ChannelId, OldChannel<'_>>,
) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut kept = Vec::new();
    for (index, channel) in channels.iter().enumerate() {
        let known = channel
            .id
            .and_then(|id| old.get(&id).map(|found| (id, found)));
        let Some((id, previous)) = known else {
            changes.push(Change::CreateChannel {
                channel: channel.clone(),
                parent,
                position: position(index),
            });
            continue;
        };
        changes.extend(edits(id, previous.entry, channel));
        if same_container(parent, previous.parent) {
            kept.push(Kept {
                index,
                old_index: previous.index,
                item: (id, channel),
            });
        } else {
            changes.push(moved_channel(id, channel, parent, index));
        }
    }
    changes.extend(
        moved(kept).map(|(index, (id, channel))| moved_channel(id, channel, parent, index)),
    );
    changes
}

/// Rename and modification of an existing channel.
fn edits(id: ChannelId, before: &ChannelEntry, after: &ChannelEntry) -> Vec<Change> {
    let mut changes = Vec::new();
    if before.name != after.name {
        changes.push(Change::RenameChannel {
            id,
            from: before.name.clone(),
            to: after.name.clone(),
        });
    }
    if before.settings != after.settings {
        changes.push(Change::UpdateChannel {
            id,
            name: after.name.clone(),
            from: before.settings.clone(),
            to: after.settings.clone(),
        });
    }
    changes
}

fn moved_channel(id: ChannelId, channel: &ChannelEntry, parent: Parent, index: usize) -> Change {
    Change::MoveChannel {
        id,
        name: channel.name.clone(),
        parent,
        position: position(index),
    }
}

/// Is the target container the original one?
fn same_container(parent: Parent, old_parent: Option<CategoryId>) -> bool {
    match parent {
        Parent::Root => old_parent.is_none(),
        Parent::Category(id) => old_parent == Some(id),
        Parent::NewCategory(_) => false,
    }
}

/// Elements that stayed in their container and must move: all except the
/// longest subsequence already in the right order, for a minimum of
/// moves.
fn moved<T>(kept: Vec<Kept<T>>) -> impl Iterator<Item = (usize, T)> {
    let order: Vec<usize> = kept.iter().map(|k| k.old_index).collect();
    let stays = longest_increasing(&order);
    kept.into_iter()
        .zip(stays)
        .filter(|(_, stays)| !stays)
        .map(|(kept, _)| (kept.index, kept.item))
}

/// Marks the elements of a longest increasing subsequence.
fn longest_increasing(values: &[usize]) -> Vec<bool> {
    let mut length = vec![1_usize; values.len()];
    let mut previous = vec![None; values.len()];
    for i in 0..values.len() {
        for j in 0..i {
            if values[j] < values[i] && length[j] + 1 > length[i] {
                length[i] = length[j] + 1;
                previous[i] = Some(j);
            }
        }
    }
    let mut marks = vec![false; values.len()];
    let best = (0..values.len()).max_by_key(|&i| (length[i], std::cmp::Reverse(i)));
    let mut cursor = best;
    while let Some(i) = cursor {
        marks[i] = true;
        cursor = previous[i];
    }
    marks
}

/// Display position of a list index.
pub(crate) fn position(index: usize) -> Position {
    Position(u32::try_from(index).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::longest_increasing;

    #[test]
    fn longest_increasing_keeps_the_most_items_in_place() {
        assert_eq!(longest_increasing(&[0, 1, 2]), [true, true, true]);
        assert_eq!(
            longest_increasing(&[1, 0]).iter().filter(|m| **m).count(),
            1
        );
        assert_eq!(longest_increasing(&[3, 0, 1, 2]), [false, true, true, true]);
        assert!(longest_increasing(&[]).is_empty());
    }
}
