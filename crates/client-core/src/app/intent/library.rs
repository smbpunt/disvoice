//! Actions of the "Your servers" tab (F173 to F179). The view only
//! says what was clicked or dropped; the arrangement is decided by the
//! model.

use super::super::library::{FolderId, Section, SortMode};
use super::super::monogram::Tint;
use crate::servers::ServerId;

/// User action on the arrangement of servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LibraryIntent {
    /// A card's star: adds to favorites or removes (F175).
    ToggleFavorite(ServerId),
    /// "New folder": creates a folder, opened in rename (F176).
    NewFolder,
    /// Opens or closes a folder's menu (F176).
    ToggleMenu(FolderId),
    /// "Color": one of the five tints (F176).
    SetColor(FolderId, Tint),
    /// Collapses or expands a folder (F176).
    ToggleCollapsed(FolderId),
    /// "Delete the folder", its second press (F176, F570).
    DeleteFolder(FolderId),
    /// « Trier » (F177).
    Sort(SortMode),
    /// A card dragged then dropped (F178).
    Drop(ServerId, DropTarget),
}

/// What a card was dropped on (F178).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropTarget {
    /// Un dossier.
    Folder(FolderId),
    /// « Sans dossier ».
    Unfiled,
    /// "Drop a server here to create a folder".
    NewFolder,
    /// Another card, shown in this section.
    Card(ServerId, Section),
}
