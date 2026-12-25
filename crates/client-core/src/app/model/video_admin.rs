//! Videos in the admin menu: right to turn on one's webcam in a channel
//! (F469), and limits of the "Server" tab (F470, F472, F473, F475). The
//! server takes the six limits at once, so a change goes with the five
//! others as the server last told them, whether they came from a request or
//! from the configuration file. The display follows the server only.

use disvoice_protocol::{ChannelId, ClientMessage, SharePolicy, VideoLimits, VideoRequest};

use super::AppModel;
use super::admin::Request;
use crate::app::command::{Command, Purpose};
use crate::app::intent::VideoLimit;
use crate::app::states::ServerStates;
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerId};
use crate::state::ServerState;

/// Request that sets the right of `channel_id` (F469).
pub(super) fn channel_webcam(channel_id: ChannelId, policy: SharePolicy) -> Request {
    let request = VideoRequest::SetChannelWebcam { channel_id, policy };
    (ClientMessage::Video(request), AdminAction::WebcamPolicy)
}

/// Changes of the limits of a server not answered yet. One request at a
/// time: a change made meanwhile waits for the answer, so that it neither
/// undoes the first one nor sends it again once refused. They outlive the
/// menu, which can be closed and opened again before the answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct LimitChanges {
    /// Those of the request on its way; empty: none is.
    sent: Vec<VideoLimit>,
    /// Those to send after its answer, in order.
    waiting: Vec<VideoLimit>,
}

/// `limits` with `limit` at its new value.
fn with(limits: VideoLimits, limit: VideoLimit) -> VideoLimits {
    let mut limits = limits;
    match limit {
        VideoLimit::ShareDefinition(definition) => limits.share_definition = definition,
        VideoLimit::ShareFrameRate(rate) => limits.share_frame_rate = rate,
        VideoLimit::ShareBitrate(bitrate) => limits.share_bitrate = bitrate,
        VideoLimit::WebcamsPerChannel(count) => limits.webcams_per_channel = count,
        VideoLimit::WebcamDefinition(definition) => limits.webcam_definition = definition,
        VideoLimit::WebcamBitrate(bitrate) => limits.webcam_bitrate = bitrate,
    }
    limits
}

/// The limits of the server with these changes, in one request.
fn request(server: ServerId, state: &ServerState, changes: &[VideoLimit]) -> Command {
    let limits = changes.iter().copied().fold(state.video_limits(), with);
    Command::Request {
        server,
        message: ClientMessage::Video(VideoRequest::SetVideoLimits { limits }),
        purpose: Purpose::VideoLimits,
    }
}

impl AppModel {
    /// Changes `limit` only, now or after the answer to the change on its
    /// way.
    pub(super) fn change_limit(
        &mut self,
        server: ServerId,
        state: &ServerState,
        limit: VideoLimit,
    ) -> Vec<Command> {
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        if !slot.limits.sent.is_empty() {
            slot.limits.waiting.push(limit);
            return Vec::new();
        }
        slot.limits.sent.push(limit);
        vec![request(server, state, &slot.limits.sent)]
    }

    /// Answer to the change on its way: a refusal is said, and the changes
    /// made meanwhile go. An accepted change is repeated with them, in case
    /// the server has not told it back yet; a refused one is not.
    pub(super) fn video_limits_answered(
        &mut self,
        server: ServerId,
        result: Result<(), RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let changes = match self.slot_mut(server) {
            Some(slot) => std::mem::take(&mut slot.limits),
            None => LimitChanges::default(),
        };
        let mut next = match result {
            Ok(()) => changes.sent,
            Err(error) => {
                self.admin_failed(server, AdminAction::VideoLimits, &error);
                Vec::new()
            }
        };
        if changes.waiting.is_empty() {
            return Vec::new();
        }
        next.extend(changes.waiting);
        let (Some(slot), Some(state)) = (self.slot_mut(server), states.state(server)) else {
            return Vec::new();
        };
        let command = request(server, state, &next);
        slot.limits.sent = next;
        vec![command]
    }
}
