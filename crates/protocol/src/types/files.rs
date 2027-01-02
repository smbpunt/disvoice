//! Files attached to messages: names, sizes and kinds (F231 to
//! F239).

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::constants::{
    DEFAULT_MAX_FILE_BYTES, MAX_FILE_BYTES, MAX_FILE_NAME_CHARS, MAX_PIXEL_SIZE,
    MAX_THUMBNAIL_BYTES, MIN_MAX_FILE_BYTES,
};
use crate::known::is_known;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::ids::FileId;
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, TextRule};

/// Rule for file names: 1 to 255 characters, one line, no edge
/// whitespace, no `/` nor `\`, no line separator nor bidirectional control,
/// neither `.` nor `..`.
#[derive(Debug)]
pub enum FileNameRule {}
impl TextRule for FileNameRule {
    const FIELD: &'static str = "name";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_FILE_NAME_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::FileName;
}

/// Name of a file, as given by its sender. Never a path: the client that
/// saves it still goes through its own safe-name function (F243).
pub type FileName = BoundedText<FileNameRule>;

/// Rule for file sizes: 1 byte to 1 GiB (F234: an empty file is refused).
#[derive(Debug)]
pub enum FileSizeRule {}
impl RangeRule for FileSizeRule {
    const FIELD: &'static str = "size";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_FILE_BYTES;
}

/// Size of a file, in bytes.
pub type FileSize = BoundedInt<FileSizeRule>;

/// Rule for thumbnail sizes: 1 byte to 256 KiB.
#[derive(Debug)]
pub enum ThumbnailSizeRule {}
impl RangeRule for ThumbnailSizeRule {
    const FIELD: &'static str = "thumbnail_size";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_THUMBNAIL_BYTES;
}

/// Size of a thumbnail, in bytes.
pub type ThumbnailSize = BoundedInt<ThumbnailSizeRule>;

/// Rule for image dimensions: 1 to 32,767 pixels.
#[derive(Debug)]
pub enum PixelSizeRule {}
impl RangeRule for PixelSizeRule {
    const FIELD: &'static str = "pixels";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_PIXEL_SIZE;
}

/// Width or height of an image, in pixels.
pub type PixelSize = BoundedInt<PixelSizeRule>;

/// Rule for the maximum size of a file set by an admin: 1 MiB to 1 GiB
/// (F259).
#[derive(Debug)]
pub enum MaxFileSizeRule {}
impl RangeRule for MaxFileSizeRule {
    const FIELD: &'static str = "max_file_bytes";
    const MIN: u64 = MIN_MAX_FILE_BYTES;
    const MAX: u64 = MAX_FILE_BYTES;
}

/// Maximum size of a file on the server, in bytes.
pub type MaxFileSize = BoundedInt<MaxFileSizeRule>;

/// Format of an image (F239). In JSON: `"png"`, `"jpeg"`, `"webp"` or
/// `"gif"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// WebP.
    Webp,
    /// GIF, animated or not.
    Gif,
}

/// What a file is, as declared by its sender: the server keeps it and
/// returns it as is, without opening the file. An image always has a
/// thumbnail, another file never.
///
/// In JSON: `{"type":"file"}` or
/// `{"type":"image","format":"png","width":800,"height":600}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FileKind {
    /// Any file, shown as a card (F243).
    File,
    /// Image, shown as a thumbnail (F240).
    Image {
        /// Format.
        format: ImageFormat,
        /// Width; only used to reserve the place of the thumbnail.
        width: PixelSize,
        /// Height; only used to reserve the place of the thumbnail.
        height: PixelSize,
    },
}

/// Words of the field `type` of a [`FileKind`].
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum FileKindWord {
    File,
    Image,
}

/// Reads the kind of a file of a message: a kind or an image format that this
/// version does not know is any file, to download (F243).
fn known_kind<'de, D: Deserializer<'de>>(deserializer: D) -> Result<FileKind, D::Error> {
    let kind = Value::deserialize(deserializer)?;
    let word = |field| kind.get(field).and_then(Value::as_str);
    let newer = word("type").is_some_and(|word| !is_known::<FileKindWord>(word))
        || word("format").is_some_and(|word| !is_known::<ImageFormat>(word));
    if newer {
        return Ok(FileKind::File);
    }
    FileKind::deserialize(kind).map_err(D::Error::custom)
}

/// File attached to a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    /// Identifier, used to download it.
    pub id: FileId,
    /// Name given by the sender.
    pub name: FileName,
    /// Size of the file.
    pub size: FileSize,
    /// Image or other file.
    #[serde(deserialize_with = "known_kind")]
    pub kind: FileKind,
}

/// Limits of the files known to every session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileLimits {
    /// Maximum size of a file.
    pub max_file_bytes: MaxFileSize,
}

impl Default for FileLimits {
    /// 10 MiB per file (F234).
    fn default() -> Self {
        const DEFAULT: MaxFileSize = MaxFileSize::constant(DEFAULT_MAX_FILE_BYTES);
        Self {
            max_file_bytes: DEFAULT,
        }
    }
}
