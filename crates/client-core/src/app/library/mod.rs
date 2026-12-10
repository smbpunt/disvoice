//! Arrangement of the "Your servers" tab (F173 to F179), pure logic:
//! favorites, folders (name, color, collapsed, content), sort and manual order.
//! The servers are designated there by their address, as in
//! `servers.json`. Nothing here reads the disk or the network: the file is
//! read and written by [`file`], and nothing of the arrangement goes to a server.

mod arrange;
mod file;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::monogram::Tint;
use crate::address::ServerAddress;
pub(crate) use arrange::Entry;
#[cfg(test)]
pub(crate) use file::LIBRARY_FILE;
pub(crate) use file::LibraryError;

/// Maximum number of characters of a folder name (F176).
pub(crate) const MAX_FOLDER_NAME_CHARS: usize = 32;

/// Folder, designated during the session; the file does not keep this
/// number, it gives them back on reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FolderId(u32);

/// Folder name: 1 to 32 characters, on one line, without blanks around
/// (F176). Validated at construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderName(String);

/// Folder name refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum FolderNameError {
    /// Nothing but blanks.
    #[error("empty folder name")]
    Empty,
    /// More than 32 characters.
    #[error("folder name too long")]
    TooLong,
    /// Line break or other control character.
    #[error("multi-line folder name")]
    MultiLine,
}

impl FolderName {
    /// Validates a typed name, without its blanks around.
    pub(crate) fn new(text: &str) -> Result<Self, FolderNameError> {
        let name = text.trim();
        if name.is_empty() {
            return Err(FolderNameError::Empty);
        }
        if name.chars().any(breaks_line) {
            return Err(FolderNameError::MultiLine);
        }
        if name.chars().count() > MAX_FOLDER_NAME_CHARS {
            return Err(FolderNameError::TooLong);
        }
        Ok(Self(name.to_owned()))
    }

    /// Le nom.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

/// Control character, or Unicode line or paragraph separator
/// (U+2028, U+2029), that `char::is_control` does not count.
fn breaks_line(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

/// Sort of the cards, applied in each section (F177).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    /// Personal mentions, then `@all`, then unreads, then name;
    /// unconnected servers last. Default.
    #[default]
    Activity,
    /// Nom.
    Name,
    /// Order chosen by dropping a card on another (F178).
    Manual,
}

impl SortMode {
    /// The three sorts, in display order.
    pub const ALL: [Self; 3] = [Self::Activity, Self::Name, Self::Manual];
}

/// Section of the tab where a card is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// « Favoris ».
    Favorites,
    /// Un dossier.
    Folder(FolderId),
    /// « Sans dossier ».
    Unfiled,
}

/// Where a card is dropped (F178).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Destination {
    /// On a folder: it is put there.
    Folder(FolderId),
    /// Sur « Sans dossier » : elle sort de son dossier.
    Unfiled,
    /// On the creation zone: a folder of this name is created with it.
    NewFolder(FolderName),
    /// On another card, shown in this section: put in the
    /// section and, in manual order, placed just before it. No effect
    /// in "Favorites", which is not a drop target, or if the folder
    /// no longer exists.
    Card(ServerAddress, Section),
}

/// User's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Folder {
    pub(crate) id: FolderId,
    pub(crate) name: FolderName,
    /// One of the five tints (F160).
    pub(crate) color: Tint,
    pub(crate) collapsed: bool,
}

/// Arrangement of the servers. A server is in one folder at most: its
/// place is a single entry of `placement` (F176).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Library {
    favorites: Vec<ServerAddress>,
    folders: Vec<Folder>,
    placement: HashMap<ServerAddress, FolderId>,
    /// Manual order; an absent server comes after, in the order of the
    /// server list.
    manual: Vec<ServerAddress>,
    sort: SortMode,
    next_id: u32,
}

impl Library {
    /// Tri choisi.
    pub(crate) fn sort(&self) -> SortMode {
        self.sort
    }

    /// Folders, in creation order.
    pub(crate) fn folders(&self) -> &[Folder] {
        &self.folders
    }

    /// Le dossier, s'il existe.
    pub(crate) fn folder(&self, id: FolderId) -> Option<&Folder> {
        self.folders.iter().find(|folder| folder.id == id)
    }

    fn folder_mut(&mut self, id: FolderId) -> Option<&mut Folder> {
        self.folders.iter_mut().find(|folder| folder.id == id)
    }

    /// Is the server a favorite?
    pub(crate) fn is_favorite(&self, server: &ServerAddress) -> bool {
        self.favorites.contains(server)
    }

    /// Folder of the server, if it has one.
    pub(crate) fn folder_of(&self, server: &ServerAddress) -> Option<FolderId> {
        self.placement.get(server).copied()
    }

    /// Adds the server to the favorites or removes it (F175); its folder
    /// does not change.
    pub(crate) fn toggle_favorite(&mut self, server: &ServerAddress) {
        if self.is_favorite(server) {
            self.favorites.retain(|known| known != server);
        } else {
            self.favorites.push(server.clone());
        }
    }

    /// Creates an empty, expanded folder, with a tint drawn in turn (F176).
    pub(crate) fn create_folder(&mut self, name: FolderName) -> FolderId {
        let id = FolderId(self.next_id);
        self.next_id += 1;
        // A `u32` fits in a `usize` on the client's platforms.
        let color = Tint::ALL[id.0 as usize % Tint::ALL.len()];
        self.folders.push(Folder {
            id,
            name,
            color,
            collapsed: false,
        });
        id
    }

    /// Renames a folder; false if it does not exist or keeps its name.
    pub(crate) fn rename_folder(&mut self, id: FolderId, name: FolderName) -> bool {
        match self.folder_mut(id) {
            Some(folder) if folder.name != name => {
                folder.name = name;
                true
            }
            Some(_) | None => false,
        }
    }

    /// Changes the color of a folder; false if nothing changes.
    pub(crate) fn set_color(&mut self, id: FolderId, color: Tint) -> bool {
        match self.folder_mut(id) {
            Some(folder) if folder.color != color => {
                folder.color = color;
                true
            }
            Some(_) | None => false,
        }
    }

    /// Collapses or expands a folder; false if it does not exist.
    pub(crate) fn toggle_collapsed(&mut self, id: FolderId) -> bool {
        let Some(folder) = self.folder_mut(id) else {
            return false;
        };
        folder.collapsed = !folder.collapsed;
        true
    }

    /// Deletes a folder: its servers go back to "No folder"
    /// (F176). False if it does not exist.
    pub(crate) fn delete_folder(&mut self, id: FolderId) -> bool {
        let before = self.folders.len();
        self.folders.retain(|folder| folder.id != id);
        self.placement.retain(|_, folder| *folder != id);
        self.folders.len() != before
    }

    /// Chooses the sort (F177); false if it already was that one.
    pub(crate) fn set_sort(&mut self, sort: SortMode) -> bool {
        let changed = self.sort != sort;
        self.sort = sort;
        changed
    }

    /// Puts the server in a folder, or takes it out of its folder.
    fn place(&mut self, server: &ServerAddress, folder: Option<FolderId>) -> bool {
        let before = self.folder_of(server);
        match folder {
            Some(id) if self.folder(id).is_some() => {
                self.placement.insert(server.clone(), id);
            }
            Some(_) => return false,
            None => {
                self.placement.remove(server);
            }
        }
        before != folder
    }

    /// Card `server` dropped (F178), `known` being the servers added
    /// in list order. Returns the folder created, if any, and
    /// whether the arrangement changed.
    pub(crate) fn drop_server(
        &mut self,
        server: &ServerAddress,
        destination: Destination,
        known: &[ServerAddress],
    ) -> (Option<FolderId>, bool) {
        if !known.contains(server) {
            return (None, false);
        }
        match destination {
            Destination::Folder(id) => (None, self.place(server, Some(id))),
            Destination::Unfiled => (None, self.place(server, None)),
            Destination::NewFolder(name) => {
                let id = self.create_folder(name);
                self.place(server, Some(id));
                (Some(id), true)
            }
            Destination::Card(target, section) => {
                (None, self.drop_on_card(server, &target, section, known))
            }
        }
    }

    fn drop_on_card(
        &mut self,
        server: &ServerAddress,
        target: &ServerAddress,
        section: Section,
        known: &[ServerAddress],
    ) -> bool {
        if server == target || !known.contains(target) {
            return false;
        }
        // "Favorites" is not a drop target, nor a vanished folder.
        let moved = match section {
            Section::Favorites => return false,
            Section::Folder(id) if self.folder(id).is_none() => return false,
            Section::Folder(id) => self.place(server, Some(id)),
            Section::Unfiled => self.place(server, None),
        };
        let reordered = self.sort == SortMode::Manual && self.place_before(server, target, known);
        moved || reordered
    }

    /// Manual order: `server` just before `target`; false if it was
    /// already there, and then nothing is written.
    fn place_before(
        &mut self,
        server: &ServerAddress,
        target: &ServerAddress,
        known: &[ServerAddress],
    ) -> bool {
        let before = self.manual_order(known);
        let mut order = before.clone();
        order.retain(|known| known != server);
        let at = order
            .iter()
            .position(|known| known == target)
            .unwrap_or(order.len());
        order.insert(at, server.clone());
        if order == before {
            return false;
        }
        self.manual = order;
        true
    }

    /// Complete manual order of the servers `known`: those already placed, then
    /// the others in list order.
    pub(crate) fn manual_order(&self, known: &[ServerAddress]) -> Vec<ServerAddress> {
        let placed = self.manual.iter().filter(|server| known.contains(server));
        let rest = known.iter().filter(|server| !self.manual.contains(server));
        placed.chain(rest).cloned().collect()
    }

    /// Forgets a server removed from the list (F179); true if it was
    /// arranged.
    pub(crate) fn forget(&mut self, server: &ServerAddress) -> bool {
        self.retain_known(|known| known != server)
    }

    /// Keeps only the servers for which `keep` is true; the
    /// others disappear from the arrangement (F179). True if one of them
    /// was there.
    pub(crate) fn retain_known(&mut self, keep: impl Fn(&ServerAddress) -> bool) -> bool {
        let count = |library: &Self| {
            library.favorites.len() + library.manual.len() + library.placement.len()
        };
        let before = count(self);
        self.favorites.retain(&keep);
        self.manual.retain(&keep);
        self.placement.retain(|server, _| keep(server));
        count(self) != before
    }
}
