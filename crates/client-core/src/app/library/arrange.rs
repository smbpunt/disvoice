//! Répartition des cartes en sections et tri (F173, F177).

use std::cmp::Ordering;

use super::super::home::Reach;
use super::{FolderId, Library, SortMode};
use crate::address::ServerAddress;

/// Serveur ajouté, tel que le tri le voit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) address: ServerAddress,
    /// Nom du serveur, ou son adresse avant la première connexion.
    pub(crate) name: String,
    /// Non-lus s'il est connecté.
    pub(crate) reach: Reach,
}

/// Cartes de chaque section, en places dans la liste donnée, déjà triées.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Arrangement {
    /// « Favoris ».
    pub(crate) favorites: Vec<usize>,
    /// Chaque dossier, dans l'ordre de création, même vide.
    pub(crate) folders: Vec<(FolderId, Vec<usize>)>,
    /// « Sans dossier ».
    pub(crate) unfiled: Vec<usize>,
}

impl Library {
    /// Range les serveurs `entries`, donnés dans l'ordre de la liste, en
    /// sections triées. Un favori est aussi dans son dossier (F175).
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

    /// Places de toutes les cartes, dans l'ordre du tri choisi ; à
    /// égalité, l'ordre de la liste (tri stable).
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

/// Activité décroissante (mentions personnelles, `@tous`, non-lus), puis
/// nom ; les serveurs non connectés en dernier, par nom (F177).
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

/// Nom, sans tenir compte des capitales.
fn by_name(left: &Entry, right: &Entry) -> Ordering {
    left.name.to_lowercase().cmp(&right.name.to_lowercase())
}
