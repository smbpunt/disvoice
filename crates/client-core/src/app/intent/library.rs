//! Actions de l'onglet « Vos serveurs » (F173 à F179). La vue ne fait que
//! dire ce qui a été cliqué ou déposé ; le rangement est décidé par le
//! modèle.

use super::super::library::{FolderId, Section, SortMode};
use super::super::monogram::Tint;
use crate::servers::ServerId;

/// Action de l'utilisateur sur le rangement des serveurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LibraryIntent {
    /// L'étoile d'une carte : ajoute aux favoris ou en retire (F175).
    ToggleFavorite(ServerId),
    /// « Nouveau dossier » : crée un dossier, ouvert en renommage (F176).
    NewFolder,
    /// Ouvre ou ferme le menu d'un dossier (F176).
    ToggleMenu(FolderId),
    /// « Renommer » : le nom du dossier devient un champ (F176).
    StartRename(FolderId),
    /// Entrée dans le champ du nom : valide le nouveau nom.
    ConfirmRename,
    /// « Couleur » : une des cinq teintes (F176).
    SetColor(FolderId, Tint),
    /// Replie ou déplie un dossier (F176).
    ToggleCollapsed(FolderId),
    /// « Supprimer le dossier », sans confirmation (F176).
    DeleteFolder(FolderId),
    /// « Trier » (F177).
    Sort(SortMode),
    /// Une carte glissée puis déposée (F178).
    Drop(ServerId, DropTarget),
}

/// Ce sur quoi une carte a été déposée (F178).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropTarget {
    /// Un dossier.
    Folder(FolderId),
    /// « Sans dossier ».
    Unfiled,
    /// « Déposez un serveur ici pour créer un dossier ».
    NewFolder,
    /// Une autre carte, montrée dans cette section.
    Card(ServerId, Section),
}
