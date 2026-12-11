//! GIF library of the server (F248 to F254). A GIF is designated by an
//! opaque identifier of its source, never by a `FileId`.

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_GIF_CURSOR_CHARS, MAX_GIF_ID_CHARS};
use crate::types::files::{FileSize, PixelSize};
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, NameRule, TextRule};

/// Rule for GIF identifiers: 1 to 128 characters among `A-Z a-z 0-9 _ -`.
#[derive(Debug)]
pub enum GifIdRule {}
impl TextRule for GifIdRule {
    const FIELD: &'static str = "gif_id";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_GIF_ID_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Opaque;
}

/// Rule for GIF page cursors: 1 to 256 characters among `A-Z a-z 0-9 _ -`.
#[derive(Debug)]
pub enum GifCursorRule {}
impl TextRule for GifCursorRule {
    const FIELD: &'static str = "cursor";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_GIF_CURSOR_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Opaque;
}

/// Opaque identifier of a proposed GIF, specific to its source (F254): the
/// client returns it as is and infers nothing from it.
pub type GifId = BoundedText<GifIdRule>;

/// Opaque pagination cursor of the GIF pages: the client returns it as is.
pub type GifCursor = BoundedText<GifCursorRule>;

/// Name of a GIF of the library: 1 to 64 characters, one line, no edge
/// whitespace.
pub type GifName = BoundedText<NameRule>;

/// GIF proposed by the library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifItem {
    /// Opaque identifier.
    pub id: GifId,
    /// Displayed name.
    pub name: GifName,
    /// Size of the GIF.
    pub size: FileSize,
    /// Width, to reserve the place of the thumbnail.
    pub width: PixelSize,
    /// Height, to reserve the place of the thumbnail.
    pub height: PixelSize,
}

/// Is the GIF library enabled (F252)? In JSON: `"enabled"` or
/// `"disabled"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GifLibraryState {
    /// GIFs enter it and can be sent; default value.
    #[default]
    Enabled,
    /// Nothing enters it; the tab is hidden; its content is kept.
    Disabled,
}
