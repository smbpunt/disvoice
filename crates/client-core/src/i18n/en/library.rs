//! « Vos serveurs », en anglais.

use crate::app::SortMode;
use crate::i18n::library::{LibraryLabel, LibraryText};

pub(crate) fn label(label: LibraryLabel) -> &'static str {
    match label {
        LibraryLabel::Favorites => "Favorites",
        LibraryLabel::Unfiled => "No folder",
        LibraryLabel::NewFolder => "New folder",
        LibraryLabel::DropZone => "Drop a server here to create a folder",
        LibraryLabel::Sort => "Sort",
        LibraryLabel::SortMode(SortMode::Activity) => "Activity",
        LibraryLabel::SortMode(SortMode::Name) => "Name",
        LibraryLabel::SortMode(SortMode::Manual) => "Manual order",
        LibraryLabel::AddFavorite => "Add to favorites",
        LibraryLabel::RemoveFavorite => "Remove from favorites",
        LibraryLabel::FolderMenu => "Folder options",
        LibraryLabel::Rename => "Rename",
        LibraryLabel::Color => "Color",
        LibraryLabel::DeleteFolder => "Delete folder",
        LibraryLabel::DeleteFolderHint => "The folder goes, its servers stay.",
        LibraryLabel::UpToDate => "Up to date",
        LibraryLabel::FolderNameInvalid => {
            "The folder name must be 1 to 32 characters, on one line"
        }
        LibraryLabel::Collapse => "Collapse folder",
        LibraryLabel::Expand => "Expand folder",
    }
}

pub(crate) fn text(text: LibraryText) -> String {
    match text {
        LibraryText::Summary { servers, folders } => format!(
            "{servers} {} in {folders} {}. Drag a card to move it.",
            plural(servers, "server sorted", "servers sorted"),
            plural(folders, "folder", "folders"),
        ),
        LibraryText::Activity {
            unread,
            mentions: 0,
        } => format!("{unread} unread"),
        LibraryText::Activity { unread, mentions } => format!("{unread} unread · @ {mentions}"),
        LibraryText::FolderCount(count) => {
            format!("{count} {}", plural(count, "server", "servers"))
        }
        LibraryText::InVoice(count) => format!("{count} in voice"),
    }
}

/// Singulier pour 1 seulement, comme en anglais.
fn plural(count: usize, one: &'static str, many: &'static str) -> &'static str {
    if count == 1 { one } else { many }
}
