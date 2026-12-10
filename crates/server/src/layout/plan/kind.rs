//! Kind of a channel: bitrate of a voice channel (F26) and right to share
//! its screen (F119), refused for a text channel.

use disvoice_protocol::{Bitrate, ChannelKind, ChannelType, SharePolicy};

use super::LayoutError;

/// Kind of a new channel (F11): a voice channel takes the default
/// bitrate, and everyone can share their screen there (F119).
pub(super) fn new_channel_kind(channel_type: ChannelType, default_bitrate: Bitrate) -> ChannelKind {
    match channel_type {
        ChannelType::Voice => ChannelKind::Voice {
            bitrate: default_bitrate,
            share: SharePolicy::default(),
        },
        ChannelType::Text => ChannelKind::Text,
    }
}

/// Changes the bitrate of a voice channel (F26); refused for a text channel.
pub(super) fn with_bitrate(
    kind: ChannelKind,
    bitrate: Bitrate,
) -> Result<ChannelKind, LayoutError> {
    match kind {
        ChannelKind::Voice { share, .. } => Ok(ChannelKind::Voice { bitrate, share }),
        ChannelKind::Text => Err(LayoutError::NotVoice),
    }
}

/// Changes the sharing right of a voice channel (F119); refused for a
/// text channel.
pub(super) fn with_share(
    kind: ChannelKind,
    share: SharePolicy,
) -> Result<ChannelKind, LayoutError> {
    match kind {
        ChannelKind::Voice { bitrate, .. } => Ok(ChannelKind::Voice { bitrate, share }),
        ChannelKind::Text => Err(LayoutError::NotVoice),
    }
}
