//! GIF library on screen (F250 to F252, F254): what the interface draws of
//! the "GIF" tab of the picker and of the "GIF" tab of the admin menu.
//! A GIF is shown by the name and thumbnail the server gave, and named by
//! its opaque identifier; nothing says where it comes from.

use std::sync::Arc;

use disvoice_protocol::GifId;

use super::{ActionView, ConfirmView, FieldView, NameView, ThumbnailView};
use crate::servers::ServerId;

/// A GIF of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifCellView {
    /// Server of the GIF: identifiers are its own.
    pub server: ServerId,
    /// Opaque identifier, returned as is.
    pub gif: GifId,
    /// Name given by the server.
    pub name: String,
    /// Box of its thumbnail, in points, from its announced sides.
    pub width: u32,
    /// Height of the box.
    pub height: u32,
    /// Its fixed thumbnail.
    pub thumbnail: ThumbnailView,
    /// Plays under the pointer (not too large).
    pub plays: bool,
    /// The whole GIF, while it plays under the pointer.
    pub animation: Option<Arc<[u8]>>,
    /// What an admin changes there; nothing in the picker.
    pub changes: Option<GifChangesView>,
}

/// Under a GIF of the admin menu (F588).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifChangesView {
    /// Its name and its pencil.
    pub name: NameView,
    /// Its trash.
    pub remove: ConfirmView,
}

/// Search of the admin menu, over the grid (F588).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifSearchView {
    /// What is typed.
    pub field: FieldView,
    /// The cross that empties it, once something is typed.
    pub clear: Option<ActionView>,
}

/// What the list shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GifListBody {
    /// GIFs, in the server's order.
    Cells(Vec<GifCellView>),
    /// Nothing to show, and why: empty library, no result, search too
    /// short, first page on its way or refused.
    Empty(String),
}

/// Under the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GifListFooter {
    /// Nothing more.
    Nothing,
    /// A page on its way.
    Loading(String),
    /// "See more".
    More(ActionView),
    /// The page was refused or lost, and "Retry".
    Failed {
        /// Why.
        text: String,
        /// Asks it again.
        retry: ActionView,
    },
}

/// GIFs shown, page after page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifListView {
    /// Number of the list: the grid restarts from the top when it changes.
    pub key: u64,
    /// The GIFs, or why there are none.
    pub body: GifListBody,
    /// Under the list.
    pub footer: GifListFooter,
}

/// "GIF" tab button of the picker (F250).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifTabView {
    /// "GIF".
    pub label: String,
    /// The tab is shown.
    pub selected: bool,
    /// Click: shows the tab.
    pub intent: super::super::intent::Intent,
}

/// "GIF" tab of the picker, shown in place of the emojis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifPickerView {
    /// The GIFs.
    pub list: GifListView,
    /// A send refused.
    pub error: Option<String>,
}

/// "GIF" tab of the admin menu (F251, F252).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminGifsView {
    /// State of the library in words.
    pub state: String,
    /// Enables or disables it, for the admins (F251).
    pub toggle: Option<ActionView>,
    /// What a disabled library still does.
    pub hint: Option<String>,
    /// "Import GIFs…", when the library is enabled.
    pub import: Option<String>,
    /// The GIFs of the library, when it is enabled.
    pub list: Option<GifListView>,
    /// The search, with the list.
    pub search: Option<GifSearchView>,
    /// Where each imported file stands.
    pub imports: Vec<String>,
    /// Forgets the finished imports.
    pub clear_imports: Option<ActionView>,
    /// Last refusal.
    pub error: Option<String>,
}
