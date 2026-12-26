//! Kind of a channel: bitrate of a voice channel (F26), rights to share a
//! screen (F119), to send a webcam (F469) and to launch music or a video
//! (F541) there, refused for a text channel.

use disvoice_protocol::{Bitrate, ChannelKind, ChannelType, PlaybackPolicy, SharePolicy};

use super::LayoutError;

/// Kind of a new channel (F11): a voice channel takes the default
/// bitrate, and everyone can share their screen (F119), send their webcam
/// (F469) and launch music or a video (F541) there.
pub(super) fn new_channel_kind(channel_type: ChannelType, default_bitrate: Bitrate) -> ChannelKind {
    match channel_type {
        ChannelType::Voice => ChannelKind::Voice {
            bitrate: default_bitrate,
            share: SharePolicy::default(),
            webcam: SharePolicy::default(),
            playback: PlaybackPolicy::default(),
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
        ChannelKind::Voice {
            share,
            webcam,
            playback,
            ..
        } => Ok(ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            playback,
        }),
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
        ChannelKind::Voice {
            bitrate,
            webcam,
            playback,
            ..
        } => Ok(ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            playback,
        }),
        ChannelKind::Text => Err(LayoutError::NotVoice),
    }
}

/// Changes the right to send a webcam in a voice channel (F469); refused for
/// a text channel.
pub(super) fn with_webcam(
    kind: ChannelKind,
    webcam: SharePolicy,
) -> Result<ChannelKind, LayoutError> {
    match kind {
        ChannelKind::Voice {
            bitrate,
            share,
            playback,
            ..
        } => Ok(ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            playback,
        }),
        ChannelKind::Text => Err(LayoutError::NotVoice),
    }
}

/// Changes the right to launch music or a video in a voice channel (F541);
/// refused for a text channel.
pub(super) fn with_playback(
    kind: ChannelKind,
    playback: PlaybackPolicy,
) -> Result<ChannelKind, LayoutError> {
    match kind {
        ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            ..
        } => Ok(ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            playback,
        }),
        ChannelKind::Text => Err(LayoutError::NotVoice),
    }
}
