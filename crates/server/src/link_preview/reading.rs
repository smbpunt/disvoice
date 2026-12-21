//! What the reading of a page or of an oEmbed answer takes and gives:
//! a response already loaded by `outbound/` (status, announced type,
//! bytes), and a card without picture plus the untrusted address of its
//! thumbnail, if any. Pure data, no input nor output.

use disvoice_protocol::{PreviewDescription, PreviewLabel, PreviewTitle};
use url::Url;

/// The only status whose body is read (F384, F385): any other answer,
/// error page included, gives no preview.
pub(crate) const STATUS_OK: u16 = 200;

/// A loaded response, as `outbound/` gives it.
pub(crate) struct Response<'a> {
    /// HTTP status.
    pub(crate) status: u16,
    /// `Content-Type` header, if any; only its `charset` is read.
    pub(crate) content_type: Option<&'a str>,
    /// Body, already bounded and decompressed.
    pub(crate) body: &'a [u8],
}

/// Texts of a card, cleaned and bounded (F416); the thumbnail is added
/// once its picture is loaded and re-encoded (T144, T146).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Card {
    /// A web page (F384).
    Page {
        site_name: Option<PreviewLabel>,
        title: PreviewTitle,
        description: Option<PreviewDescription>,
    },
    /// A YouTube video (F385); the card shows "YouTube" as site name.
    Video {
        title: PreviewTitle,
        author: Option<PreviewLabel>,
    },
}

impl Card {
    /// The content of the preview, with its thumbnail if one was obtained;
    /// the server stores it first (`stored::StoredContent::card`).
    #[cfg(test)]
    pub(crate) fn into_content(
        self,
        thumbnail: Option<disvoice_protocol::PreviewPicture>,
    ) -> disvoice_protocol::PreviewContent {
        use disvoice_protocol::PreviewContent;
        match self {
            Self::Page {
                site_name,
                title,
                description,
            } => PreviewContent::Page {
                site_name,
                title,
                description,
                thumbnail,
            },
            Self::Video { title, author } => PreviewContent::Video {
                title,
                author,
                thumbnail,
            },
        }
    }
}

/// A card and the address of its thumbnail: `http` or `https` only,
/// untrusted, to be loaded through the whole check of `outbound/` (F402
/// to F405) and never kept nor sent to a client (F417).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reading {
    pub(crate) card: Card,
    pub(crate) thumbnail: Option<Url>,
}
