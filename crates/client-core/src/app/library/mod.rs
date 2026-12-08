//! Rangement de l'onglet « Vos serveurs » (F173 à F179), logique pure :
//! favoris, dossiers (nom, couleur, replié, contenu), tri et ordre manuel.
//! Les serveurs y sont désignés par leur adresse, comme dans
//! `servers.json`. Rien ici ne lit le disque ni le réseau : le fichier est
//! lu et écrit par [`file`], et rien du rangement ne part vers un serveur.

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

/// Nombre maximal de caractères d'un nom de dossier (F176).
pub(crate) const MAX_FOLDER_NAME_CHARS: usize = 32;

/// Dossier, désigné pendant la session ; le fichier ne garde pas ce
/// numéro, il les redonne à la lecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FolderId(u32);

/// Nom de dossier : 1 à 32 caractères, sur une ligne, sans blancs autour
/// (F176). Validé à la construction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FolderName(String);

/// Nom de dossier refusé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum FolderNameError {
    /// Rien d'autre que des blancs.
    #[error("nom de dossier vide")]
    Empty,
    /// Plus de 32 caractères.
    #[error("nom de dossier trop long")]
    TooLong,
    /// Retour à la ligne ou autre caractère de contrôle.
    #[error("nom de dossier sur plusieurs lignes")]
    MultiLine,
}

impl FolderName {
    /// Valide un nom saisi, sans ses blancs autour.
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

/// Caractère de contrôle, ou séparateur de ligne ou de paragraphe Unicode
/// (U+2028, U+2029), que `char::is_control` ne compte pas.
fn breaks_line(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

/// Tri des cartes, appliqué dans chaque section (F177).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    /// Mentions personnelles, puis `@tous`, puis non-lus, puis nom ;
    /// serveurs non connectés en dernier. Par défaut.
    #[default]
    Activity,
    /// Nom.
    Name,
    /// Ordre choisi en déposant une carte sur une autre (F178).
    Manual,
}

impl SortMode {
    /// Les trois tris, dans l'ordre d'affichage.
    pub const ALL: [Self; 3] = [Self::Activity, Self::Name, Self::Manual];
}

/// Section de l'onglet où une carte est montrée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// « Favoris ».
    Favorites,
    /// Un dossier.
    Folder(FolderId),
    /// « Sans dossier ».
    Unfiled,
}

/// Où une carte est déposée (F178).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Destination {
    /// Sur un dossier : elle y est rangée.
    Folder(FolderId),
    /// Sur « Sans dossier » : elle sort de son dossier.
    Unfiled,
    /// Sur la zone de création : un dossier de ce nom est créé avec elle.
    NewFolder(FolderName),
    /// Sur une autre carte, montrée dans cette section : rangée dans la
    /// section et, en ordre manuel, placée juste avant elle. Sans effet
    /// dans « Favoris », qui n'est pas une cible de dépôt, ou si le dossier
    /// n'existe plus.
    Card(ServerAddress, Section),
}

/// Dossier de l'utilisateur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Folder {
    pub(crate) id: FolderId,
    pub(crate) name: FolderName,
    /// Une des cinq teintes (F160).
    pub(crate) color: Tint,
    pub(crate) collapsed: bool,
}

/// Rangement des serveurs. Un serveur est dans un dossier au plus : sa
/// place est une seule entrée de `placement` (F176).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Library {
    favorites: Vec<ServerAddress>,
    folders: Vec<Folder>,
    placement: HashMap<ServerAddress, FolderId>,
    /// Ordre manuel ; un serveur absent vient après, dans l'ordre de la
    /// liste des serveurs.
    manual: Vec<ServerAddress>,
    sort: SortMode,
    next_id: u32,
}

impl Library {
    /// Tri choisi.
    pub(crate) fn sort(&self) -> SortMode {
        self.sort
    }

    /// Dossiers, dans l'ordre de création.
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

    /// Le serveur est-il un favori ?
    pub(crate) fn is_favorite(&self, server: &ServerAddress) -> bool {
        self.favorites.contains(server)
    }

    /// Dossier du serveur, s'il en a un.
    pub(crate) fn folder_of(&self, server: &ServerAddress) -> Option<FolderId> {
        self.placement.get(server).copied()
    }

    /// Ajoute le serveur aux favoris ou l'en retire (F175) ; son dossier
    /// ne change pas.
    pub(crate) fn toggle_favorite(&mut self, server: &ServerAddress) {
        if self.is_favorite(server) {
            self.favorites.retain(|known| known != server);
        } else {
            self.favorites.push(server.clone());
        }
    }

    /// Crée un dossier vide, déplié, d'une teinte tirée à son tour (F176).
    pub(crate) fn create_folder(&mut self, name: FolderName) -> FolderId {
        let id = FolderId(self.next_id);
        self.next_id += 1;
        // Un `u32` tient dans un `usize` sur les plateformes du client.
        let color = Tint::ALL[id.0 as usize % Tint::ALL.len()];
        self.folders.push(Folder {
            id,
            name,
            color,
            collapsed: false,
        });
        id
    }

    /// Renomme un dossier ; faux s'il n'existe pas ou garde son nom.
    pub(crate) fn rename_folder(&mut self, id: FolderId, name: FolderName) -> bool {
        match self.folder_mut(id) {
            Some(folder) if folder.name != name => {
                folder.name = name;
                true
            }
            Some(_) | None => false,
        }
    }

    /// Change la couleur d'un dossier ; faux si rien ne change.
    pub(crate) fn set_color(&mut self, id: FolderId, color: Tint) -> bool {
        match self.folder_mut(id) {
            Some(folder) if folder.color != color => {
                folder.color = color;
                true
            }
            Some(_) | None => false,
        }
    }

    /// Replie ou déplie un dossier ; faux s'il n'existe pas.
    pub(crate) fn toggle_collapsed(&mut self, id: FolderId) -> bool {
        let Some(folder) = self.folder_mut(id) else {
            return false;
        };
        folder.collapsed = !folder.collapsed;
        true
    }

    /// Supprime un dossier : ses serveurs reviennent dans « Sans dossier »
    /// (F176). Faux s'il n'existe pas.
    pub(crate) fn delete_folder(&mut self, id: FolderId) -> bool {
        let before = self.folders.len();
        self.folders.retain(|folder| folder.id != id);
        self.placement.retain(|_, folder| *folder != id);
        self.folders.len() != before
    }

    /// Choisit le tri (F177) ; faux si c'était déjà celui-là.
    pub(crate) fn set_sort(&mut self, sort: SortMode) -> bool {
        let changed = self.sort != sort;
        self.sort = sort;
        changed
    }

    /// Range le serveur dans un dossier, ou le sort de son dossier.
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

    /// Carte `server` déposée (F178), `known` étant les serveurs ajoutés
    /// dans l'ordre de la liste. Rend le dossier créé, s'il y en a un, et
    /// si le rangement a changé.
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
        // « Favoris » n'est pas une cible de dépôt, ni un dossier disparu.
        let moved = match section {
            Section::Favorites => return false,
            Section::Folder(id) if self.folder(id).is_none() => return false,
            Section::Folder(id) => self.place(server, Some(id)),
            Section::Unfiled => self.place(server, None),
        };
        let reordered = self.sort == SortMode::Manual && self.place_before(server, target, known);
        moved || reordered
    }

    /// Ordre manuel : `server` juste avant `target` ; faux s'il y était
    /// déjà, et alors rien n'est écrit.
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

    /// Ordre manuel complet des serveurs `known` : ceux déjà placés, puis
    /// les autres dans l'ordre de la liste.
    pub(crate) fn manual_order(&self, known: &[ServerAddress]) -> Vec<ServerAddress> {
        let placed = self.manual.iter().filter(|server| known.contains(server));
        let rest = known.iter().filter(|server| !self.manual.contains(server));
        placed.chain(rest).cloned().collect()
    }

    /// Oublie un serveur retiré de la liste (F179) ; vrai s'il était
    /// rangé.
    pub(crate) fn forget(&mut self, server: &ServerAddress) -> bool {
        self.retain_known(|known| known != server)
    }

    /// Ne garde que les serveurs pour lesquels `keep` est vrai ; les
    /// autres disparaissent du rangement (F179). Vrai si l'un d'eux y
    /// était.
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
