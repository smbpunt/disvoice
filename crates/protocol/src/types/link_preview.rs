//! Link preview of a message (F381 to F388, F415 to F418): a card for a page
//! or a video, or a picture for a direct image link. Every text is a
//! bounded type, so a client never depends on the server's cleaning.

use serde::{Deserialize, Serialize};

use crate::constants::{
    MAX_PREVIEW_PICTURE_ID_CHARS, MAX_PREVIEW_PICTURE_PIXELS, MAX_PREVIEW_THUMBNAIL_PIXELS,
};
use crate::error::ValidationError;
use crate::known::Named;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::preview_address::{PreviewAddress, PreviewUrl};
use crate::types::preview_host::PreviewHost;
use crate::types::preview_text::{PreviewDescription, PreviewLabel, PreviewTitle};
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, TextRule};

/// Rule of [`PreviewPictureId`]: 1 to 64 characters among
/// `A-Z a-z 0-9 _ -`.
#[derive(Debug)]
pub enum PreviewPictureIdRule {}
impl TextRule for PreviewPictureIdRule {
    const FIELD: &'static str = "picture_id";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_PREVIEW_PICTURE_ID_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Opaque;
}

/// Opaque identifier of a picture of a link preview, drawn at random by the
/// server (F388): it says nothing about the content and is never a
/// `FileId`. The picture is downloaded by `GET /previews/<id>`.
pub type PreviewPictureId = BoundedText<PreviewPictureIdRule>;

/// Rule of [`PreviewPixels`]: 1 to 1,600 pixels.
#[derive(Debug)]
pub enum PreviewPixelsRule {}
impl RangeRule for PreviewPixelsRule {
    const FIELD: &'static str = "pixels";
    const MIN: u64 = 1;
    const MAX: u64 = MAX_PREVIEW_PICTURE_PIXELS;
}

/// Width or height of a picture of a link preview, in pixels (F388).
pub type PreviewPixels = BoundedInt<PreviewPixelsRule>;

/// Picture of a link preview, re-encoded and served by the server (F388,
/// F413). A thumbnail fits in 400 × 400 pixels, a displayed picture in
/// 1,600 × 1,600.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewPicture {
    /// Identifier, for `GET /previews/<id>`.
    pub id: PreviewPictureId,
    /// Width, in pixels.
    pub width: PreviewPixels,
    /// Height, in pixels.
    pub height: PreviewPixels,
}

impl PreviewPicture {
    /// Does the picture fit in a thumbnail (F388)?
    fn fits_thumbnail(&self) -> bool {
        self.width.get() <= MAX_PREVIEW_THUMBNAIL_PIXELS
            && self.height.get() <= MAX_PREVIEW_THUMBNAIL_PIXELS
    }
}

/// What a link preview shows (F384 to F386). In JSON, tagged by `kind`:
/// `page`, `video` or `image`; a field that can be `null` must be present.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PreviewContent {
    /// Web page (F384).
    Page {
        /// Name of the site (`og:site_name`); `null`: none.
        #[serde(deserialize_with = "Option::deserialize")]
        site_name: Option<PreviewLabel>,
        /// Title: never absent, a page without a title has no preview.
        title: PreviewTitle,
        /// Description; `null`: none.
        #[serde(deserialize_with = "Option::deserialize")]
        description: Option<PreviewDescription>,
        /// Thumbnail; `null`: none.
        #[serde(deserialize_with = "Option::deserialize")]
        thumbnail: Option<PreviewPicture>,
    },
    /// YouTube video (F385).
    Video {
        /// Title of the video.
        title: PreviewTitle,
        /// Name of the channel; `null`: none.
        #[serde(deserialize_with = "Option::deserialize")]
        author: Option<PreviewLabel>,
        /// Thumbnail; `null`: none.
        #[serde(deserialize_with = "Option::deserialize")]
        thumbnail: Option<PreviewPicture>,
    },
    /// Direct link to an image (F386): shown in the chat instead of a card.
    Image {
        /// Thumbnail, in the thread.
        thumbnail: PreviewPicture,
        /// Displayed picture, in the viewer.
        picture: PreviewPicture,
    },
}

/// Words of the field `kind` of a [`PreviewContent`].
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PreviewKind {
    Page,
    Video,
    Image,
}

/// A message whose preview shows something unknown is read without it.
impl Named for LinkPreview {
    type Word = PreviewKind;
    const AT: &'static str = "/content/kind";
}

impl PreviewContent {
    /// The thumbnail, if any.
    pub fn thumbnail(&self) -> Option<&PreviewPicture> {
        match self {
            Self::Page { thumbnail, .. } | Self::Video { thumbnail, .. } => thumbnail.as_ref(),
            Self::Image { thumbnail, .. } => Some(thumbnail),
        }
    }
}

/// Link preview of a message (F381): the first link of its text, as the
/// server read it. `url` is the link as written, to find it in the text;
/// `address` its normalised form, the only one shown and opened (F417);
/// `host` the host of `address`, shown on the card (F418).
///
/// In JSON: `{"url", "address", "host", "content"}`. Built only if `host`
/// is the host of `address` and the thumbnail fits in 400 × 400 pixels;
/// otherwise the frame is invalid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawLinkPreview", into = "RawLinkPreview")]
pub struct LinkPreview {
    url: PreviewUrl,
    address: PreviewAddress,
    host: PreviewHost,
    content: PreviewContent,
}

#[derive(Serialize, Deserialize)]
struct RawLinkPreview {
    url: PreviewUrl,
    address: PreviewAddress,
    host: PreviewHost,
    content: PreviewContent,
}

impl LinkPreview {
    /// Validates and builds the preview.
    pub fn new(
        url: PreviewUrl,
        address: PreviewAddress,
        host: PreviewHost,
        content: PreviewContent,
    ) -> Result<Self, ValidationError> {
        if !is_host_of(&address, &host) {
            return Err(ValidationError::Inconsistent { field: "host" });
        }
        if content
            .thumbnail()
            .is_some_and(|thumbnail| !thumbnail.fits_thumbnail())
        {
            return Err(ValidationError::Inconsistent { field: "thumbnail" });
        }
        Ok(Self {
            url,
            address,
            host,
            content,
        })
    }

    /// The link, as written in the message.
    pub fn url(&self) -> &PreviewUrl {
        &self.url
    }

    /// Normalised address: the only one shown and opened (F387, F417).
    pub fn address(&self) -> &PreviewAddress {
        &self.address
    }

    /// Real host of the link (F418).
    pub fn host(&self) -> &PreviewHost {
        &self.host
    }

    /// What the preview shows.
    pub fn content(&self) -> &PreviewContent {
        &self.content
    }
}

/// Is `host` the host of `address`: what follows the scheme starts with it,
/// then ends or goes on with a port, a path, a query or a fragment?
fn is_host_of(address: &PreviewAddress, host: &PreviewHost) -> bool {
    let Some(rest) = address.after_scheme().strip_prefix(host.as_str()) else {
        return false;
    };
    let rest = match rest.strip_prefix(':') {
        Some(port) => port.trim_start_matches(|c: char| c.is_ascii_digit()),
        None => rest,
    };
    rest.is_empty() || rest.starts_with(['/', '?', '#'])
}

impl TryFrom<RawLinkPreview> for LinkPreview {
    type Error = ValidationError;
    fn try_from(raw: RawLinkPreview) -> Result<Self, Self::Error> {
        Self::new(raw.url, raw.address, raw.host, raw.content)
    }
}

impl From<LinkPreview> for RawLinkPreview {
    fn from(preview: LinkPreview) -> Self {
        Self {
            url: preview.url,
            address: preview.address,
            host: preview.host,
            content: preview.content,
        }
    }
}
