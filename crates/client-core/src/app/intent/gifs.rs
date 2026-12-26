//! Actions on the GIF library of the server (F250 to F252): the "GIF" tab
//! of the composer's emoji picker, and the "GIF" tab of the admin menu.
//! A GIF is named by the opaque identifier its source gave (F254).

use std::path::PathBuf;

use disvoice_protocol::{GifId, GifLibraryState};

/// User action on the GIF library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GifIntent {
    /// "GIF" tab of the composer's picker: the most sent first (F250).
    ShowTab,
    /// Next page of the GIFs shown (picker or admin menu).
    More,
    /// The shown page was refused or lost: asked again.
    Retry,
    /// Click on a GIF of the picker: sent in the displayed channel, in a
    /// message of its own, as a reply if a "Reply to" strip is shown
    /// (F250).
    Send(GifId),
    /// GIFs the shown list drew in its last draw (the visible rows): only
    /// their thumbnails are fetched, and the GIF playing stops once it is
    /// scrolled away. Not a gesture of the user.
    Near(Vec<GifId>),
    /// The pointer stayed on a GIF of the picker: it plays.
    Hover(GifId),
    /// The pointer left a GIF of the picker: it stops, its memory let go.
    Unhover(GifId),
    /// Admin menu: these files, chosen in the system's picker, are
    /// imported into the library (F251).
    Import(Vec<PathBuf>),
    /// Admin menu: starts renaming a GIF, in [`super::Field::GifName`].
    StartRename(GifId),
    /// Admin menu: validates the name typed.
    ConfirmRename,
    /// Admin menu: leaves the renaming.
    CancelRename,
    /// Admin menu: removes a GIF from the library; messages already sent
    /// keep it (F251).
    Remove(GifId),
    /// Admin menu: enables or disables the library (F252).
    SetLibrary(GifLibraryState),
    /// Admin menu: forgets the outcomes of the finished imports.
    ClearImports,
}

impl GifIntent {
    /// Does this action belong to the "GIF" tab of the admin menu (and
    /// thus pass under it)? The picker's own actions do not.
    pub(crate) fn in_admin_menu(&self) -> bool {
        match self {
            Self::More
            | Self::Retry
            | Self::Import(_)
            | Self::StartRename(_)
            | Self::ConfirmRename
            | Self::CancelRename
            | Self::Remove(_)
            | Self::SetLibrary(_)
            | Self::ClearImports
            | Self::Near(_) => true,
            Self::ShowTab | Self::Send(_) | Self::Hover(_) | Self::Unhover(_) => false,
        }
    }
}
