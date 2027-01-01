//! Difference of the roles (F618), recognized by their identifier, or by their
//! kind or their name for those that the file did not give one.

use disvoice_protocol::{RoleId, RoleName, RoleNameKey};

use super::super::document::{Renames, RoleEntry, recognized};
use super::RoleChange;
use super::order::{Kept, moved, position};

/// The roles of both documents, side by side: those of `after`, each with the
/// one of `before` that it is, its identifier and its rank.
fn pairs<'a>(
    before: &'a [RoleEntry],
    after: &'a [RoleEntry],
) -> impl Iterator<Item = (&'a RoleEntry, Option<(RoleId, usize, &'a RoleEntry)>)> {
    let known = recognized(before, after).into_iter().map(|rank| {
        let old = before.get(rank?)?;
        Some((old.id?, rank?, old))
    });
    after.iter().zip(known)
}

/// The new name of each role that has another one, by the key of the old one.
pub(super) fn renames(before: &[RoleEntry], after: &[RoleEntry]) -> Renames {
    let renamed = pairs(before, after).filter_map(|(role, old)| {
        let (_, _, old) = old?;
        (old.name != role.name).then(|| (old.name.key(), role.name.clone()))
    });
    renamed.collect()
}

/// The names of the roles that go, which another one has in `after`. One that had
/// no identifier does not go: it gets one.
pub(super) fn taken_names(before: &[RoleEntry], after: &[RoleEntry]) -> Vec<RoleNameKey> {
    let known = recognized(before, after);
    let gone = before.iter().enumerate();
    let gone = gone.filter(|(rank, role)| role.id.is_some() && !known.contains(&Some(*rank)));
    let gone = gone.map(|(_, role)| role.name.key());
    gone.filter(|name| after.iter().any(|role| role.name.key() == *name))
        .collect()
}

/// Creations, renamings, modifications and moves, then the deletions apart:
/// whatever quotes a role is changed before it goes.
pub(super) fn diff_roles(
    before: &[RoleEntry],
    after: &[RoleEntry],
) -> (Vec<RoleChange>, Vec<RoleChange>) {
    let mut changes = Vec::new();
    let mut kept: Vec<Kept<(RoleId, &RoleName)>> = Vec::new();
    for (index, (role, old)) in pairs(before, after).enumerate() {
        let Some((id, old_index, old)) = old else {
            changes.push(RoleChange::Create {
                role: role.clone(),
                position: position(index),
            });
            continue;
        };
        if old.name != role.name {
            changes.push(RoleChange::Rename {
                id,
                from: old.name.clone(),
                to: role.name.clone(),
            });
        }
        if old.settings != role.settings {
            changes.push(RoleChange::Update {
                id,
                name: role.name.clone(),
                from: old.settings.clone(),
                to: role.settings.clone(),
            });
        }
        kept.push(Kept {
            index,
            old_index,
            item: (id, &role.name),
        });
    }
    let stays: Vec<RoleId> = kept.iter().map(|kept| kept.item.0).collect();
    changes.extend(moved(kept).map(|(index, (id, name))| RoleChange::Move {
        id,
        name: name.clone(),
        position: position(index),
    }));
    let gone = before.iter().filter_map(|role| {
        let id = role.id.filter(|id| !stays.contains(id))?;
        Some(RoleChange::Delete {
            id,
            name: role.name.clone(),
        })
    });
    (changes, gone.collect())
}
