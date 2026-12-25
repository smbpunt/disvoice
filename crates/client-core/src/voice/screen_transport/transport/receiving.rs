//! Receiving side of the `screen` session: pictures and sounds of the watched
//! videos, slot by slot ([`Receptions`]).
//!
//! [`Receptions`]: crate::voice::screen_transport::reception::Receptions

use std::time::{Duration, Instant};

use disvoice_protocol::{TrackRole, VideoSlot};
use str0m::media::{KeyframeRequestKind, MediaData};

use super::{Transport, VIDEO_CLOCK};
use crate::voice::screen_transport::ReceivedVideo;
use crate::voice::screen_transport::mark::mark_of;
use crate::voice::screen_transport::reception::Picture;

impl Transport {
    pub(super) fn on_media(&mut self, data: MediaData) {
        let mark = mark_of(&data.ext_vals);
        match self.negotiation.lines().role(data.mid) {
            Some(TrackRole::ViewAudio { slot }) => {
                let time = data.time.numer();
                self.receptions.sound(slot, mark, time, data.data);
            }
            Some(TrackRole::View { slot }) => {
                let picture = Picture {
                    contiguous: data.contiguous,
                    keyframe: data.is_keyframe(),
                    video: ReceivedVideo {
                        timestamp: Duration::from_micros(
                            data.time.numer() * 1_000_000 / VIDEO_CLOCK,
                        ),
                        data: data.data,
                    },
                };
                let now = Instant::now();
                if self.receptions.picture(slot, mark, picture, now) {
                    self.request_keyframe(slot);
                }
            }
            // Sent, never received.
            Some(
                TrackRole::ShareFull
                | TrackRole::ShareLight
                | TrackRole::ShareAudio
                | TrackRole::WebcamFull
                | TrackRole::WebcamLight,
            )
            | None => {}
        }
    }

    /// Asks the server for a key frame (PLI) on the picture track of a slot.
    pub(super) fn request_keyframe(&mut self, slot: VideoSlot) {
        let Some(mid) = self.negotiation.lines().mid(TrackRole::View { slot }) else {
            return;
        };
        if let Some(mut writer) = self.rtc.writer(mid)
            && let Err(error) = writer.request_keyframe(None, KeyframeRequestKind::Pli)
        {
            tracing::debug!("key frame request impossible: {error}");
        }
    }
}
