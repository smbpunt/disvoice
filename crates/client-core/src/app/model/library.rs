//! "Your servers" tab (F173 to F179): the arrangement, the folder being
//! renamed and the open menu. The arrangement itself is decided
//! by [`Library`]; here, servers go from their session number to
//! their address, and each change is saved in the client
//! folder, never sent to a server.

use super::super::command::Command;
use super::super::field_text::{FieldText, Revisions};
use super::super::focus::Form;
use super::super::intent::{DropTarget, Intent, LibraryIntent};
use super::super::library::{Destination, FolderId, FolderName, Library};
use super::AppModel;
use crate::address::ServerAddress;
use crate::i18n::{Lang, LibraryLabel};
use crate::servers::ServerId;

/// Arrangement and what the tab has in progress.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Shelf {
    pub(crate) library: Library,
    /// Folder whose name is a field (F176).
    pub(crate) renaming: Option<FolderRename>,
    /// Folder whose menu is open (F176).
    pub(crate) menu: Option<FolderId>,
}

/// Renaming of a folder in progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderRename {
    pub(crate) folder: FolderId,
    pub(crate) name: FieldText,
    /// The last validated name was refused.
    pub(crate) invalid: bool,
}

impl Shelf {
    /// The name of the folder being renamed was edited.
    pub(super) fn edit_name(&mut self, text: String) {
        if let Some(renaming) = self.renaming.as_mut() {
            renaming.name.edited(text);
        }
    }

    /// Esc: closes the menu if it is open, otherwise abandons the
    /// renaming; false if there was neither.
    pub(super) fn cancel(&mut self) -> bool {
        self.menu.take().is_some() || self.renaming.take().is_some()
    }

    /// Any action other than those of the tab closes the menu; Esc closes it
    /// too, but alone (see [`Shelf::cancel`]).
    pub(super) fn close_menu_unless(&mut self, intent: &Intent) {
        if !matches!(intent, Intent::Library(_) | Intent::Cancel) {
            self.menu = None;
        }
    }

    /// Renaming closed without Enter or Esc (field left): the name is
    /// validated if acceptable, abandoned otherwise. True if the arrangement
    /// changed.
    fn finish_rename(&mut self) -> bool {
        let Some(renaming) = self.renaming.take() else {
            return false;
        };
        match FolderName::new(renaming.name.text()) {
            Ok(name) => self.library.rename_folder(renaming.folder, name),
            Err(_) => false,
        }
    }

    /// Opens the name of a folder as a field; another renaming in progress
    /// is closed first. True if the arrangement changed.
    fn start_rename(&mut self, folder: FolderId, revisions: &mut Revisions) -> bool {
        let finished = self.finish_rename();
        if let Some(name) = self
            .library
            .folder(folder)
            .map(|folder| folder.name.as_str())
        {
            self.renaming = Some(FolderRename {
                folder,
                name: FieldText::written(name, revisions),
                invalid: false,
            });
        }
        finished
    }

    /// Enter in the field: the name is validated, or refused and the field
    /// stays open.
    fn confirm_rename(&mut self) -> bool {
        let Some(renaming) = self.renaming.as_mut() else {
            return false;
        };
        match FolderName::new(renaming.name.text()) {
            Ok(name) => {
                let folder = renaming.folder;
                self.renaming = None;
                self.library.rename_folder(folder, name)
            }
            Err(_) => {
                renaming.invalid = true;
                false
            }
        }
    }

    fn delete_folder(&mut self, folder: FolderId) -> bool {
        if self
            .renaming
            .as_ref()
            .is_some_and(|renaming| renaming.folder == folder)
        {
            self.renaming = None;
        }
        self.library.delete_folder(folder)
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
    pub(super) fn library_intent(&mut self, intent: LibraryIntent) -> Vec<Command> {
        let open = self.shelf.menu.take();
        let changed = match intent {
            LibraryIntent::ToggleFavorite(server) => match self.address(server) {
                Some(address) => {
                    self.shelf.library.toggle_favorite(&address);
                    true
                }
                None => false,
            },
            LibraryIntent::NewFolder => self.new_folder(),
            LibraryIntent::ToggleMenu(folder) => {
                self.shelf.menu = (open != Some(folder)
                    && self.shelf.library.folder(folder).is_some())
                .then_some(folder);
                false
            }
            LibraryIntent::StartRename(folder) => {
                self.shelf.start_rename(folder, &mut self.revisions)
            }
            LibraryIntent::ConfirmRename => self.shelf.confirm_rename(),
            LibraryIntent::SetColor(folder, color) => self.shelf.library.set_color(folder, color),
            LibraryIntent::ToggleCollapsed(folder) => self.shelf.library.toggle_collapsed(folder),
            LibraryIntent::DeleteFolder(folder) => self.shelf.delete_folder(folder),
            LibraryIntent::Sort(sort) => self.shelf.library.set_sort(sort),
            LibraryIntent::Drop(server, target) => self.drop_card(server, target),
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
    fn new_folder(&mut self) -> bool {
        let Some(name) = new_folder_name(self.lang()) else {
            return false;
        };
        let folder = self.shelf.library.create_folder(name);
        self.shelf.start_rename(folder, &mut self.revisions);
        true
    }

    /// The name field no longer has focus (other tab, server opened,
    /// blocking window, panel): the renaming is closed, validated if the
    /// name is acceptable (F176).
    pub(super) fn end_rename_out_of_focus(&mut self) -> Vec<Command> {
        if self.shelf.renaming.is_none() || self.keyboard_form() == Some(Form::FolderName) {
            return Vec::new();
        }
        if self.shelf.finish_rename() {
            vec![self.save_library()]
        } else {
            Vec::new()
        }
    }

    /// Card dropped (F178); a folder created by the drop zone
    /// opens for renaming, like "New folder".
    fn drop_card(&mut self, server: ServerId, target: DropTarget) -> bool {
        let Some(address) = self.address(server) else {
            return false;
        };
        let destination = match target {
            DropTarget::Folder(folder) => Destination::Folder(folder),
            DropTarget::Unfiled => Destination::Unfiled,
            DropTarget::NewFolder => match new_folder_name(self.lang()) {
                Some(name) => Destination::NewFolder(name),
                None => return false,
            },
            DropTarget::Card(card, section) => match self.address(card) {
                Some(card) => Destination::Card(card, section),
                None => return false,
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
        if let Some(folder) = created {
            self.shelf.start_rename(folder, &mut self.revisions);
        }
        changed
    }

    /// Address of a server of the list.
    fn address(&self, server: ServerId) -> Option<ServerAddress> {
        self.slot(server).map(|slot| slot.saved.address.clone())
    }
}
