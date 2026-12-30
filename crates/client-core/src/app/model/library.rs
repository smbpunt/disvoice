//! "Your servers" tab (F173 to F179): the arrangement and the
//! open menu of a folder. The arrangement itself is decided
//! by [`Library`]; here, servers go from their session number to
//! their address, and each change is saved in the client
//! folder, never sent to a server.

use super::super::command::Command;
use super::super::inline_edit::EditTarget;
use super::super::intent::{DropTarget, Intent, LibraryIntent};
use super::super::library::{Destination, FolderId, FolderName, Library};
use super::super::states::ServerStates;
use super::AppModel;
use crate::address::ServerAddress;
use crate::i18n::{Lang, LibraryLabel};
use crate::servers::ServerId;

/// Arrangement and what the tab has in progress.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Shelf {
    pub(crate) library: Library,
    /// Folder whose menu is open (F176).
    pub(crate) menu: Option<FolderId>,
}

impl Shelf {
    /// Any action other than those of the tab closes the menu; Esc closes it
    /// too, but alone.
    pub(super) fn close_menu_unless(&mut self, intent: &Intent) {
        if !matches!(intent, Intent::Library(_) | Intent::Cancel) {
            self.menu = None;
        }
    }
}

/// Name of a folder just created (F176).
fn new_folder_name(lang: Lang) -> Option<FolderName> {
    FolderName::new(LibraryLabel::NewFolder.text(lang)).ok()
}

impl AppModel {
    /// Arrangement read back at launch; what designates a server absent from
    /// the list is ignored (F179).
    pub(crate) fn set_library(&mut self, mut library: Library) {
        let saved = &self.saved;
        library.retain_known(|server| saved.get(server).is_some());
        self.shelf.library = library;
    }

    /// Action of the "Your servers" tab; the changed arrangement is
    /// saved.
    pub(super) fn library_intent(
        &mut self,
        intent: LibraryIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let open = self.shelf.menu.take();
        let changed = match intent {
            LibraryIntent::ToggleFavorite(server) => match self.address(server) {
                Some(address) => {
                    self.shelf.library.toggle_favorite(&address);
                    true
                }
                None => false,
            },
            LibraryIntent::NewFolder => return self.new_folder(states),
            LibraryIntent::ToggleMenu(folder) => {
                self.shelf.menu = (open != Some(folder)
                    && self.shelf.library.folder(folder).is_some())
                .then_some(folder);
                false
            }
            LibraryIntent::SetColor(folder, color) => self.shelf.library.set_color(folder, color),
            LibraryIntent::ToggleCollapsed(folder) => self.shelf.library.toggle_collapsed(folder),
            LibraryIntent::DeleteFolder(folder) => self.shelf.library.delete_folder(folder),
            LibraryIntent::Sort(sort) => self.shelf.library.set_sort(sort),
            LibraryIntent::Drop(server, target) => return self.drop_card(server, target, states),
        };
        if changed {
            vec![self.save_library()]
        } else {
            Vec::new()
        }
    }

    /// Saving of the arrangement (F179).
    pub(super) fn save_library(&self) -> Command {
        Command::SaveLibrary(Box::new(self.shelf.library.clone()))
    }

    /// "New folder": created, then opened for renaming (F176).
    fn new_folder(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(name) = new_folder_name(self.lang()) else {
            return Vec::new();
        };
        let folder = self.shelf.library.create_folder(name);
        self.name_new_folder(folder, states)
    }

    /// A folder just created, by the button or by a drop: saved, its name
    /// ready to be replaced. The name that was being changed is left first.
    fn name_new_folder(&mut self, folder: FolderId, states: &dyn ServerStates) -> Vec<Command> {
        let mut commands = self.edit_name(EditTarget::Folder(folder), states);
        commands.push(self.save_library());
        commands
    }

    /// Card dropped (F178); a folder created by the drop zone
    /// opens for renaming, like "New folder".
    fn drop_card(
        &mut self,
        server: ServerId,
        target: DropTarget,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(address) = self.address(server) else {
            return Vec::new();
        };
        let destination = match target {
            DropTarget::Folder(folder) => Destination::Folder(folder),
            DropTarget::Unfiled => Destination::Unfiled,
            DropTarget::NewFolder => match new_folder_name(self.lang()) {
                Some(name) => Destination::NewFolder(name),
                None => return Vec::new(),
            },
            DropTarget::Card(card, section) => match self.address(card) {
                Some(card) => Destination::Card(card, section),
                None => return Vec::new(),
            },
        };
        let known: Vec<ServerAddress> = self
            .saved
            .iter()
            .map(|saved| saved.address.clone())
            .collect();
        let (created, changed) = self
            .shelf
            .library
            .drop_server(&address, destination, &known);
        match created {
            Some(folder) => self.name_new_folder(folder, states),
            None => changed.then(|| self.save_library()).into_iter().collect(),
        }
    }

    /// Address of a server of the list.
    fn address(&self, server: ServerId) -> Option<ServerAddress> {
        self.slot(server).map(|slot| slot.saved.address.clone())
    }
}
