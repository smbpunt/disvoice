//! What enters the library (F249, F251): a sent or imported file that is a
//! GIF by its signature and was announced as a GIF image, with its
//! thumbnail and its dimensions. Its name is that of its file without the
//! extension. Every GIF sent in a channel open to all counts for "the most
//! sent" (F250).

use disvoice_protocol::{
    FileName, FileSize, GifLibraryState, GifName, MAX_NAME_CHARS, PixelSize, UploadContent,
};

use super::rules::announced_gif;
use super::source::GifContent;
use crate::files::{BlobHash, PendingUpload, Signature};
use crate::rights::{self, ChannelPolicy};
use crate::storage::StoreError;

/// Name given when a file name leaves nothing usable.
const FALLBACK_NAME: &str = "GIF";

/// A GIF that enters the library, or that is sent again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GifEntry {
    /// Name in the library, for a GIF not in it yet.
    pub(crate) name: GifName,
    /// Content of the GIF: one entry per content.
    pub(crate) file: BlobHash,
    /// Content of its fixed thumbnail.
    pub(crate) thumbnail: BlobHash,
    /// Size of the GIF.
    pub(crate) size: FileSize,
    /// Dimensions announced by its sender.
    pub(crate) width: PixelSize,
    /// Dimensions announced by its sender.
    pub(crate) height: PixelSize,
}

impl From<GifContent> for GifEntry {
    fn from(gif: GifContent) -> Self {
        Self {
            name: gif.item.name,
            file: gif.file,
            thumbnail: gif.thumbnail,
            size: gif.item.size,
            width: gif.item.width,
            height: gif.item.height,
        }
    }
}

/// Writing of the GIFs sent in the channels open to all.
pub(crate) trait GifIntake {
    /// A GIF was sent: a content new to the library enters it, counted
    /// once; a GIF of the library counts one more send; a removed GIF stays
    /// out, its count unchanged (F249, F250).
    fn admit_gif(&mut self, entry: &GifEntry) -> Result<(), StoreError>;
}

/// The upload as a GIF named `name`, if it is one: its signature is a GIF's,
/// it was announced as a GIF image, and both its parts are received.
pub(crate) fn entry_of_upload(upload: &PendingUpload, name: GifName) -> Option<GifEntry> {
    if upload.signature != Signature::Gif {
        return None;
    }
    if !announced_gif(&upload.spec.content) {
        return None;
    }
    let UploadContent::Image { width, height, .. } = upload.spec.content else {
        return None;
    };
    Some(GifEntry {
        name,
        file: upload.file.clone()?,
        thumbnail: upload.thumbnail.clone()?,
        size: upload.spec.size,
        width,
        height,
    })
}

/// Name of a GIF that enters the library by itself: its file name without
/// the extension, cut to the length of a name (F249). `None` never happens:
/// the fallback name is valid.
pub(crate) fn gif_name(file: &FileName) -> Option<GifName> {
    named(stem(file.as_str()))
}

/// `full` without its last extension, unless nothing would be left.
pub(crate) fn stem(full: &str) -> &str {
    match full.rsplit_once('.') {
        Some((stem, _)) if !stem.trim().is_empty() => stem,
        Some(_) | None => full,
    }
}

/// `text` cut to the length of a name and trimmed, or the fallback name.
/// `None` never happens: the fallback name is valid.
pub(crate) fn named(text: &str) -> Option<GifName> {
    let cut: String = text.chars().take(MAX_NAME_CHARS).collect();
    GifName::new(cut.trim())
        .or_else(|_| GifName::new(FALLBACK_NAME))
        .ok()
}

/// Name of the file of a GIF sent from the library (F250): its name, or
/// its last part after a `/` (a GIF of a sub-folder of the drop folder,
/// F274), then `.gif`. `None` never happens: the fallback name is valid.
pub(crate) fn file_name(name: &GifName) -> Option<FileName> {
    let full = name.as_str();
    let last = full.rsplit('/').next().unwrap_or(full).trim();
    [full, last]
        .into_iter()
        .filter(|text| !text.is_empty())
        .find_map(|text| FileName::new(format!("{text}.gif")).ok())
        .or_else(|| FileName::new(format!("{FALLBACK_NAME}.gif")).ok())
}

/// Do the GIFs of a message of a channel set by `policy` enter the library,
/// or count as sends of its GIFs? The library must be enabled, and the
/// channel open to all (F249, F252).
pub(crate) fn feeds(policy: ChannelPolicy, state: GifLibraryState) -> bool {
    match state {
        GifLibraryState::Enabled => rights::feeds_gif_library(policy),
        GifLibraryState::Disabled => false,
    }
}

/// Brings the GIFs of a message into the library, or counts them as sent,
/// if the channel feeds it.
pub(crate) fn admit_all<S: GifIntake>(
    store: &mut S,
    (policy, state): (ChannelPolicy, GifLibraryState),
    entries: &[GifEntry],
) -> Result<(), StoreError> {
    if !feeds(policy, state) {
        return Ok(());
    }
    entries.iter().try_for_each(|entry| store.admit_gif(entry))
}

#[cfg(test)]
mod tests;
