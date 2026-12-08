//! Onglet « Vos serveurs » (F173 à F179) : le rangement, le dossier en
//! cours de renommage et le menu ouvert. Le rangement lui-même est décidé
//! par [`Library`] ; ici, les serveurs passent de leur numéro de session à
//! leur adresse, et chaque changement est enregistré dans le dossier du
//! client, jamais envoyé à un serveur.

use super::super::command::Command;
use super::super::field_text::{FieldText, Revisions};
use super::super::focus::Form;
use super::super::intent::{DropTarget, Intent, LibraryIntent};
use super::super::library::{Destination, FolderId, FolderName, Library};
use super::AppModel;
use crate::address::ServerAddress;
use crate::i18n::{Lang, LibraryLabel};
use crate::servers::ServerId;

/// Rangement et ce que l'onglet a en cours.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Shelf {
    pub(crate) library: Library,
    /// Dossier dont le nom est un champ (F176).
    pub(crate) renaming: Option<FolderRename>,
    /// Dossier dont le menu est ouvert (F176).
    pub(crate) menu: Option<FolderId>,
}

/// Renommage d'un dossier en cours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderRename {
    pub(crate) folder: FolderId,
    pub(crate) name: FieldText,
    /// Le dernier nom validé a été refusé.
    pub(crate) invalid: bool,
}

impl Shelf {
    /// Le nom du dossier en renommage a été modifié.
    pub(super) fn edit_name(&mut self, text: String) {
        if let Some(renaming) = self.renaming.as_mut() {
            renaming.name.edited(text);
        }
    }

    /// Échap : ferme le menu s'il est ouvert, sinon abandonne le
    /// renommage ; faux s'il n'y avait ni l'un ni l'autre.
    pub(super) fn cancel(&mut self) -> bool {
        self.menu.take().is_some() || self.renaming.take().is_some()
    }

    /// Toute autre action que celles de l'onglet ferme le menu ; Échap le
    /// ferme aussi, mais seul (voir [`Shelf::cancel`]).
    pub(super) fn close_menu_unless(&mut self, intent: &Intent) {
        if !matches!(intent, Intent::Library(_) | Intent::Cancel) {
            self.menu = None;
        }
    }

    /// Renommage clos sans Entrée ni Échap (champ quitté) : le nom est
    /// validé s'il est acceptable, abandonné sinon. Vrai si le rangement a
    /// changé.
    fn finish_rename(&mut self) -> bool {
        let Some(renaming) = self.renaming.take() else {
            return false;
        };
        match FolderName::new(renaming.name.text()) {
            Ok(name) => self.library.rename_folder(renaming.folder, name),
            Err(_) => false,
        }
    }

    /// Ouvre le nom d'un dossier en champ ; un autre renommage en cours
    /// est d'abord clos. Vrai si le rangement a changé.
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

    /// Entrée dans le champ : le nom est validé, ou refusé et le champ
    /// reste ouvert.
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

/// Nom d'un dossier qu'on vient de créer (F176).
fn new_folder_name(lang: Lang) -> Option<FolderName> {
    FolderName::new(LibraryLabel::NewFolder.text(lang)).ok()
}

impl AppModel {
    /// Rangement relu au lancement ; ce qui désigne un serveur absent de
    /// la liste est ignoré (F179).
    pub(crate) fn set_library(&mut self, mut library: Library) {
        let saved = &self.saved;
        library.retain_known(|server| saved.get(server).is_some());
        self.shelf.library = library;
    }

    /// Action de l'onglet « Vos serveurs » ; le rangement changé est
    /// enregistré.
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

    /// Enregistrement du rangement (F179).
    pub(super) fn save_library(&self) -> Command {
        Command::SaveLibrary(Box::new(self.shelf.library.clone()))
    }

    /// « Nouveau dossier » : créé, puis ouvert en renommage (F176).
    fn new_folder(&mut self) -> bool {
        let Some(name) = new_folder_name(self.lang()) else {
            return false;
        };
        let folder = self.shelf.library.create_folder(name);
        self.shelf.start_rename(folder, &mut self.revisions);
        true
    }

    /// Le champ du nom n'a plus la main (autre onglet, serveur ouvert,
    /// fenêtre bloquante, panneau) : le renommage est clos, validé si le
    /// nom est acceptable (F176).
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

    /// Carte déposée (F178) ; un dossier créé par la zone de dépôt
    /// s'ouvre en renommage, comme « Nouveau dossier ».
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

    /// Adresse d'un serveur de la liste.
    fn address(&self, server: ServerId) -> Option<ServerAddress> {
        self.slot(server).map(|slot| slot.saved.address.clone())
    }
}
