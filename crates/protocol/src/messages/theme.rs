//! Messages added by protocol 13: the theme of the server (F506, F507). The
//! snapshot only names it: its values travel here, its image over HTTP.

use serde::{Deserialize, Serialize};

use crate::types::binary::ThemeId;
use crate::types::ids::UploadId;
use crate::types::theme::{ServerTheme, ThemeValues};
use crate::types::values::RequestId;

/// Request of protocol 13, tagged by the `type` field; carried by
/// `ClientMessage::Theme`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ThemeRequest {
    /// Gives the server this theme, in place of the current one (admins,
    /// F506).
    SetServerTheme {
        /// The file of the theme, as its author wrote it.
        values: ThemeValues,
        /// Finished upload of its background image; `null`: a theme without
        /// image. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        background: Option<UploadId>,
    },
    /// Removes the theme of the server (admins, F506).
    RemoveServerTheme,
    /// Requests the theme of the server; answer `server_theme`.
    FetchServerTheme,
}

/// Message of the server of protocol 13, tagged by the `type` field;
/// carried by `ServerMessage::Theme`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ThemeEvent {
    /// Answer to `fetch_server_theme`, to the requester only, right after
    /// the `ack`.
    ServerTheme {
        /// Answered request.
        request_id: RequestId,
        /// Current theme; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        theme: Option<ServerTheme>,
    },
    /// The theme of the server changed, sent to everyone: replaces `theme`
    /// of `welcome`.
    ServerThemeChanged {
        /// New theme; `null`: none. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        theme: Option<ThemeId>,
    },
}
