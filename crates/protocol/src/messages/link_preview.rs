//! Messages added by protocol 10: link previews (F381 to F428). No message
//! carries the state of a loading nor the cause of a failure (F424): a
//! preview arrives whole, or nothing arrives.

use serde::{Deserialize, Serialize};

use crate::messages::edits::LinkPreviewSettingsEdit;
use crate::types::ids::{ChannelId, MessageId};
use crate::types::link_preview::LinkPreview;
use crate::types::preview_host::PreviewDomains;
use crate::types::profile::FeatureState;

/// Settings of the link previews (F398): in `link_preview_settings`, the
/// fields `state`, `allowed_domains` and `blocked_domains`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkPreviewSettings {
    /// Previews enabled or not (F399).
    pub state: FeatureState,
    /// Non-empty: only the links of these domains have a preview.
    pub allowed_domains: PreviewDomains,
    /// The links of these domains never have a preview.
    pub blocked_domains: PreviewDomains,
}

/// Message of the server of protocol 10, tagged by the `type` field;
/// carried by `ServerMessage::LinkPreview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LinkPreviewEvent {
    /// The preview of a message was obtained (F391), sent to those who can
    /// read the message.
    LinkPreviewAdded {
        /// Channel or conversation of the message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
        /// Its preview.
        preview: LinkPreview,
    },
    /// The preview of a message was removed by its author or an admin, or
    /// its first link changed (F394, F395, F397), sent to those who can
    /// read the message.
    LinkPreviewRemoved {
        /// Channel or conversation of the message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
    },
    /// An admin removed the preview of one of my messages (F395), sent to
    /// the author alone, for the banner.
    LinkPreviewModerated {
        /// Channel or conversation of the message.
        channel_id: ChannelId,
        /// Message.
        message_id: MessageId,
    },
    /// Settings of the link previews, to admins: answer to
    /// `get_link_preview_settings` right after its `ack`, and broadcast
    /// after every change (F398). In JSON, the fields `state`,
    /// `allowed_domains` and `blocked_domains`.
    LinkPreviewSettings(LinkPreviewSettings),
}

/// Request of protocol 10, tagged by the `type` field; carried by
/// `ClientMessage::LinkPreview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LinkPreviewRequest {
    /// Removes the preview of a message, for everyone: its author, or an
    /// admin who can read it (F394, F395).
    RemoveLinkPreview {
        /// Message.
        message_id: MessageId,
    },
    /// Asks for the settings of the link previews (admins); answer
    /// `link_preview_settings`.
    GetLinkPreviewSettings,
    /// Changes the settings of the link previews (admins, F398); what is left
    /// out stays as it is. In JSON, the fields `state`, `allowed_domains` and
    /// `blocked_domains`.
    SetLinkPreviewSettings(LinkPreviewSettingsEdit),
}
