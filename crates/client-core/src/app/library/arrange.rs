//! Distribution of the cards into sections and sorting (F173, F177).

use std::cmp::Ordering;

use super::super::home::Reach;
use super::{FolderId, Library, SortMode};
use crate::address::ServerAddress;

/// Server added, as the sort sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) address: ServerAddress,
    /// Name of the server, or its address before the first connection.
    pub(crate) name: String,
    /// Unreads if connected.
    pub(crate) reach: Reach,
}

/// Cards of each section, as places in the given list, already sorted.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Arrangement {
    /// « Favoris ».
    pub(crate) favorites: Vec<usize>,
    /// Each folder, in creation order, even empty.
    pub(crate) folders: Vec<(FolderId, Vec<usize>)>,
    /// « Sans dossier ».
    pub(crate) unfiled: Vec<usize>,
}

impl Library {
    /// Arranges the servers `entries`, given in list order, into
    /// sorted sections. A favorite is also in its folder (F175).
    pub(crate) fn arrange(&self, entries: &[Entry]) -> Arrangement {
        let mut arrangement = Arrangement {
            folders: self
                .folders
                .iter()
                .map(|folder| (folder.id, Vec::new()))
                .collect(),
            ..Arrangement::default()
        };
        for index in self.sorted(entries) {
            let address = &entries[index].address;
            if self.is_favorite(address) {
                arrangement.favorites.push(index);
            }
            let folder = self.folder_of(address).and_then(|id| {
                arrangement
                    .folders
                    .iter_mut()
                    .find(|(folder, _)| *folder == id)
            });
            match folder {
                Some((_, cards)) => cards.push(index),
                None => arrangement.unfiled.push(index),
            }
        }
        arrangement
    }

    /// Places of all the cards, in the order of the chosen sort; on a
    /// tie, the list order (stable sort).
    fn sorted(&self, entries: &[Entry]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..entries.len()).collect();
        match self.sort {
            SortMode::Activity => {
                order.sort_by(|left, right| by_activity(&entries[*left], &entries[*right]));
            }
            SortMode::Name => {
                order.sort_by(|left, right| by_name(&entries[*left], &entries[*right]));
            }
            SortMode::Manual => {
                let known: Vec<ServerAddress> =
                    entries.iter().map(|entry| entry.address.clone()).collect();
                let manual = self.manual_order(&known);
                order.sort_by_key(|index| {
                    manual
                        .iter()
                        .position(|server| *server == entries[*index].address)
                });
            }
        }
        order
    }
}

/// Decreasing activity (personal mentions, `@all`, unreads), then
/// name; unconnected servers last, by name (F177).
fn by_activity(left: &Entry, right: &Entry) -> Ordering {
    match (left.reach, right.reach) {
        (Reach::Online(left_activity), Reach::Online(right_activity)) => right_activity
            .cmp(&left_activity)
            .then_with(|| by_name(left, right)),
        (Reach::Online(_), Reach::Unreachable) => Ordering::Less,
        (Reach::Unreachable, Reach::Online(_)) => Ordering::Greater,
        (Reach::Unreachable, Reach::Unreachable) => by_name(left, right),
    }
}

/// Name, ignoring capitals.
fn by_name(left: &Entry, right: &Entry) -> Ordering {
    left.name.to_lowercase().cmp(&right.name.to_lowercase())
}
