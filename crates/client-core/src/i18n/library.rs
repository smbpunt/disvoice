//! Onglet « Vos serveurs » : sections, cartes, dossiers et tri (F173 à
//! F178).

use super::{Lang, en, fr};
use crate::app::SortMode;

/// Libellé court de l'onglet « Vos serveurs ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryLabel {
    /// Section des favoris (F173).
    Favorites,
    /// Section des serveurs hors dossier (F173).
    Unfiled,
    /// Bouton qui crée un dossier, et nom du dossier créé (F176).
    NewFolder,
    /// Zone où déposer une carte pour créer un dossier (F178).
    DropZone,
    /// Choix du tri (F177).
    Sort,
    /// Un des trois tris (F177).
    SortMode(SortMode),
    /// Étoile d'une carte hors des favoris (F175).
    AddFavorite,
    /// Étoile d'une carte favorite (F175).
    RemoveFavorite,
    /// Bouton du menu d'un dossier (F176).
    FolderMenu,
    /// Infobulle du crayon d'un dossier (F176, F568).
    Rename,
    /// Entrée du menu : couleur (F176).
    Color,
    /// Entrée du menu : supprimer (F176).
    DeleteFolder,
    /// Infobulle de cette entrée : ce qui sera perdu (F569).
    DeleteFolderHint,
    /// Serveur connecté sans non-lu (F174).
    UpToDate,
    /// Nom de dossier refusé (F176).
    FolderNameInvalid,
    /// Bouton qui replie un dossier déplié (F176).
    Collapse,
    /// Bouton qui déplie un dossier replié (F176).
    Expand,
}

impl LibraryLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::library::label(self),
            Lang::En => en::library::label(self),
        }
    }
}

/// Phrase de l'onglet « Vos serveurs », avec ses paramètres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryText {
    /// Sous le titre : serveurs et dossiers (F173).
    Summary {
        /// Serveurs ajoutés.
        servers: usize,
        /// Dossiers.
        folders: usize,
    },
    /// Non-lus et mentions d'une carte (F174).
    Activity {
        /// Messages non lus.
        unread: u64,
        /// Mentions non lues, personnelles et `@tous`.
        mentions: u64,
    },
    /// Nombre de serveurs d'un dossier.
    FolderCount(usize),
    /// Personnes en vocal sur un serveur (F174).
    InVoice(usize),
}

impl LibraryText {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::library::text(self),
            Lang::En => en::library::text(self),
        }
    }
}
