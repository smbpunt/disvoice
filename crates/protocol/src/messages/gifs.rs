//! Fields of the GIF library messages (F248 to F254).

use serde::{Deserialize, Serialize};

use crate::types::gifs::{GifCursor, GifId, GifItem, GifName};
use crate::types::ids::{ChannelId, MessageId, UploadId};
use crate::types::text::SearchQuery;
use crate::types::values::RequestId;

/// `fetch_gifs`: requests a page of GIFs; answer `gifs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetchGifs {
    /// Searched name, by the rule of the search (F221); `null`: the most
    /// sent.
    pub query: Option<SearchQuery>,
    /// Page after this cursor; `null`: the first.
    pub cursor: Option<GifCursor>,
}

/// `send_gif`: sends this GIF in the channel, as the file of a message
/// without text (F250).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendGif {
    /// Targeted channel.
    pub channel_id: ChannelId,
    /// GIF.
    pub gif_id: GifId,
    /// Message it replies to; `null`: none.
    pub reply_to: Option<MessageId>,
}

/// `import_gif`: brings a complete upload of target `gif_library` into the
/// library (admins, F251).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportGif {
    /// Upload.
    pub upload_id: UploadId,
    /// Name in the library.
    pub name: GifName,
}

/// `rename_gif`: renames a GIF of the library (admins).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenameGif {
    /// GIF.
    pub gif_id: GifId,
    /// New name.
    pub name: GifName,
}

/// `gifs`: page of GIFs, right after the `ack` of `fetch_gifs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GifPage {
    /// Answered request.
    pub request_id: RequestId,
    /// `GIF_PAGE_SIZE` GIFs at most.
    pub items: Vec<GifItem>,
    /// Cursor of the next page; `null`: no more.
    pub next: Option<GifCursor>,
}
