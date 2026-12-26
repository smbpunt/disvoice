//! Outgoing webcam (F457, F471, F476): a camera already in its preview, then,
//! from "Share" on, the same capture for the channel. Same hub and same
//! encoding threads as a share, without sound.

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{VideoKind, VideoLimits, WantedVersions, WebcamDefinition};

use super::camera::OpenCamera;
use super::hub::{NewSound, Takeover};
use super::outgoing::Outgoing;
use crate::media::pacing::Terms;
use crate::media::{MediaError, VideoCodecs};

/// Webcam in progress. Dropped, nothing more goes out, its threads stop and its
/// camera is released, without waiting for them ([`super::Cameras::released`]).
pub(crate) struct WebcamSender {
    pub(crate) video: Outgoing,
    limits: VideoLimits,
    /// Definition chosen: the limits of the server may lower what goes out.
    definition: WebcamDefinition,
    /// `None` while it changes its definition: the last image goes on.
    camera: Option<OpenCamera>,
}

impl WebcamSender {
    /// "Share": the first image sent is the first one the camera captures from
    /// now on (F486).
    pub(crate) fn start(
        camera: OpenCamera,
        codecs: Arc<dyn VideoCodecs>,
        limits: VideoLimits,
        wanted: WantedVersions,
    ) -> Result<Self, MediaError> {
        let definition = camera.definition();
        let terms = Terms::webcam(definition, &limits);
        let video = Outgoing::start(VideoKind::Webcam, codecs, terms, wanted, Duration::ZERO)?;
        let mut sender = Self {
            video,
            limits,
            definition,
            camera: None,
        };
        sender.adopt(camera);
        Ok(sender)
    }

    /// Films with another camera, or with the same one after
    /// [`Self::lend_camera`]: nothing of the previous one goes out any more, and
    /// it is released. A camera that went away before the click changes
    /// nothing (F456).
    pub(crate) fn replace(&mut self, camera: OpenCamera) -> Result<(), MediaError> {
        if camera.ended().borrow().is_some() {
            return Err(MediaError::Stopped);
        }
        self.adopt(camera);
        Ok(())
    }

    fn adopt(&mut self, camera: OpenCamera) {
        self.definition = camera.definition();
        let terms = Terms::webcam(self.definition, &self.limits);
        self.video.expect_terms(terms);
        let takeover = Takeover {
            sound: NewSound::Kept,
            terms,
        };
        camera.feed.go_live_from_now(&self.video.hub, takeover);
        // Dropped after the takeover: released in its own thread.
        self.camera = Some(camera);
    }

    /// Gives the camera, to read it in another definition: the last image goes
    /// on until [`Self::replace`]. `None` if it is already lent.
    pub(crate) fn lend_camera(&mut self) -> Option<OpenCamera> {
        self.camera.take()
    }

    /// New limits of the server, applied from the next image on.
    pub(crate) fn set_limits(&mut self, limits: VideoLimits) {
        self.limits = limits;
        self.video
            .set_terms(Terms::webcam(self.definition, &limits));
    }
}
