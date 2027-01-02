//! Videos in the admin menu: limits of the "Server" tab (F470, F472, F473,
//! F475). A change goes alone (F624): the limits it does not touch stay as the
//! server has them, those another admin or the configuration file has just
//! changed included. The display follows the server only.

use disvoice_protocol::{ClientMessage, Edit, VideoLimitsEdit, VideoRequest};

use super::AppModel;
use crate::app::command::{Command, Purpose};
use crate::app::intent::VideoLimit;
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerId};

/// Changes of the limits of a server not answered yet. One request at a
/// time: a change made meanwhile waits for the answer, so that two changes of
/// one limit arrive in order. They outlive the menu, which can be closed and
/// opened again before the answer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) enum LimitChanges {
    /// No request is on its way.
    #[default]
    Settled,
    /// One is, and these changes go after its answer, in order.
    Sent(Vec<VideoLimit>),
}

/// `edit` with `limit` at its new value.
fn with(mut edit: VideoLimitsEdit, limit: VideoLimit) -> VideoLimitsEdit {
    match limit {
        VideoLimit::ShareDefinition(definition) => edit.share_definition = Edit::To(definition),
        VideoLimit::ShareFrameRate(rate) => edit.share_frame_rate = Edit::To(rate),
        VideoLimit::ShareBitrate(bitrate) => edit.share_bitrate = Edit::To(bitrate),
        VideoLimit::WebcamsPerChannel(count) => edit.webcams_per_channel = Edit::To(count),
        VideoLimit::WebcamDefinition(definition) => edit.webcam_definition = Edit::To(definition),
        VideoLimit::WebcamBitrate(bitrate) => edit.webcam_bitrate = Edit::To(bitrate),
    }
    edit
}

/// These changes only, in one request.
fn request(server: ServerId, changes: impl IntoIterator<Item = VideoLimit>) -> Command {
    let limits = changes.into_iter().fold(VideoLimitsEdit::default(), with);
    Command::Request {
        server,
        message: ClientMessage::Video(VideoRequest::SetVideoLimits { limits }),
        purpose: Purpose::VideoLimits,
    }
}

impl AppModel {
    /// Changes `limit` only, now or after the answer to the change on its
    /// way.
    pub(super) fn change_limit(&mut self, server: ServerId, limit: VideoLimit) -> Vec<Command> {
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        match &mut slot.limits {
            LimitChanges::Sent(waiting) => {
                waiting.push(limit);
                Vec::new()
            }
            LimitChanges::Settled => {
                slot.limits = LimitChanges::Sent(Vec::new());
                vec![request(server, [limit])]
            }
        }
    }

    /// Answer to the change on its way: a refusal is said, and the changes
    /// made meanwhile go, without it.
    pub(super) fn video_limits_answered(
        &mut self,
        server: ServerId,
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        if let Err(error) = result {
            self.admin_failed(server, AdminAction::VideoLimits, &error);
        }
        let Some(slot) = self.slot_mut(server) else {
            return Vec::new();
        };
        match std::mem::take(&mut slot.limits) {
            LimitChanges::Sent(waiting) if !waiting.is_empty() => {
                slot.limits = LimitChanges::Sent(Vec::new());
                vec![request(server, waiting)]
            }
            LimitChanges::Sent(_) | LimitChanges::Settled => Vec::new(),
        }
    }
}
