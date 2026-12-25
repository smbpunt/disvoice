//! Videos as the server tells them (protocol 12).

use disvoice_protocol::{
    ShareInfo, UserId, VideoEvent, VideoKind, VideoSlot, ViewMark, ViewVersion, WantedVersions,
};

use super::ServerState;

/// Versions of my own videos that someone receives (F468). The server says
/// it once, sometimes before my share is linked to its session, and does not
/// repeat it: the last list is kept here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct WantedOfMine {
    share: WantedVersions,
    webcam: WantedVersions,
}

impl WantedOfMine {
    fn of(&mut self, kind: VideoKind) -> &mut WantedVersions {
        match kind {
            VideoKind::Share => &mut self.share,
            VideoKind::Webcam => &mut self.webcam,
        }
    }
}

impl ServerState {
    /// Version really served to this view of mine, under this mark, when my
    /// connection is too slow for what I ask (F487): lighter, or paused if its
    /// picture is cut. `None`: served as asked.
    pub fn lowered_view(&self, slot: VideoSlot, mark: ViewMark) -> Option<ViewVersion> {
        let mut views = self.lowered.as_slice().iter();
        views
            .find(|view| (view.slot, view.mark) == (slot, mark))
            .map(|view| view.version)
    }

    /// Versions of my share or of my webcam to encode and send (F468):
    /// none until the server asks for one.
    pub fn wanted_versions(&self, kind: VideoKind) -> &WantedVersions {
        match kind {
            VideoKind::Share => &self.wanted.share,
            VideoKind::Webcam => &self.wanted.webcam,
        }
    }

    pub(super) fn share_started(&mut self, share: ShareInfo) {
        self.share_stopped(share.user_id);
        self.shares.push(share);
    }

    pub(super) fn share_stopped(&mut self, user_id: UserId) {
        self.shares.retain(|share| share.user_id != user_id);
        self.nothing_wanted(user_id, VideoKind::Share);
    }

    /// A video that starts or stops is wanted by nobody: the server does not
    /// say it.
    fn nothing_wanted(&mut self, user_id: UserId, kind: VideoKind) {
        if user_id == self.me {
            *self.wanted.of(kind) = WantedVersions::default();
        }
    }

    /// Applies a message of protocol 12.
    pub(super) fn video_event(&mut self, event: &VideoEvent) {
        match event {
            VideoEvent::VideoLimitsChanged { limits } => self.video_limits = *limits,
            // In place: the shares keep the order of their announcement.
            VideoEvent::ShareUpdated { share } => {
                if let Some(known) = self
                    .shares
                    .iter_mut()
                    .find(|known| known.user_id == share.user_id)
                {
                    *known = *share;
                }
            }
            VideoEvent::VideoVersionsWanted { kind, versions } => {
                *self.wanted.of(*kind) = versions.clone();
            }
            VideoEvent::WebcamStarted { user_id, .. }
            | VideoEvent::WebcamStopped { user_id, .. } => {
                self.nothing_wanted(*user_id, VideoKind::Webcam);
            }
            VideoEvent::VideoViewsServed { views } => self.lowered = views.clone(),
            // The viewers come with the task that shows them.
            VideoEvent::ShareWatchers { .. } => {}
        }
    }
}
