//! Music and videos in the admin menu: right to launch in a channel (F541)
//! and switch of the whole server (F542). The display follows the server
//! only, whether the change came from here or from the configuration file.

use disvoice_protocol::{ChannelId, ClientMessage, FeatureState, PlaybackPolicy, PlaybackRequest};

use super::admin::Request;
use crate::i18n::AdminAction;

/// Request that sets who may launch in `channel_id` (F541).
pub(super) fn channel_right(channel_id: ChannelId, policy: PlaybackPolicy) -> Request {
    let request = PlaybackRequest::SetChannelPlayback { channel_id, policy };
    (
        ClientMessage::Playback(request),
        AdminAction::PlaybackPolicy,
    )
}

/// Request that switches the function on or off for the server (F542).
pub(super) fn switch(state: FeatureState) -> Request {
    let request = PlaybackRequest::SetPlaybackEnabled { state };
    (
        ClientMessage::Playback(request),
        AdminAction::PlaybackSwitch,
    )
}
