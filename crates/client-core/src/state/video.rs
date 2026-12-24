//! Videos as the server tells them (protocol 12).

use disvoice_protocol::VideoEvent;

use super::ServerState;

impl ServerState {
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
            // Never sent yet: the webcams, the versions and the viewers come
            // with the tasks that show them.
            VideoEvent::WebcamStarted { .. }
            | VideoEvent::WebcamStopped { .. }
            | VideoEvent::VideoVersionsWanted { .. }
            | VideoEvent::VideoViewsServed { .. }
            | VideoEvent::ShareWatchers { .. } => {}
        }
    }
}
