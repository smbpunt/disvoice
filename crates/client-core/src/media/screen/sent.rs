//! Outgoing videos of a voice participant, a share and a webcam at once at
//! most (F457), whether a session carries them or not.

use disvoice_protocol::{VideoKind, VideoLimits, WantedVersions};

use crate::media::sender::{Outgoing, ShareSender, WebcamSender};
use crate::media::{Demand, LatestFrame, MediaError, OpenCamera, PreparedShare, SameSource};

/// Share and webcam that go out.
#[derive(Default)]
pub(super) struct SentVideos {
    pub(super) share: Option<ShareSender>,
    pub(super) webcam: Option<WebcamSender>,
}

impl SentVideos {
    pub(super) fn is_empty(&self) -> bool {
        self.share.is_none() && self.webcam.is_none()
    }

    fn video(&mut self, kind: VideoKind) -> Option<&mut Outgoing> {
        match kind {
            VideoKind::Share => self.share.as_mut().map(|share| &mut share.video),
            VideoKind::Webcam => self.webcam.as_mut().map(|webcam| &mut webcam.video),
        }
    }

    /// Those in progress.
    pub(super) fn videos(&mut self) -> impl Iterator<Item = &mut Outgoing> {
        let share = self.share.as_mut().map(|share| &mut share.video);
        let webcam = self.webcam.as_mut().map(|webcam| &mut webcam.video);
        share.into_iter().chain(webcam)
    }

    /// What the link must carry for both.
    pub(super) fn demand(&self) -> Demand {
        let demand = |video: &Outgoing| video.demand();
        let share = self.share.as_ref().map(|share| demand(&share.video));
        let webcam = self.webcam.as_ref().map(|webcam| demand(&webcam.video));
        Demand {
            share: share.unwrap_or_default(),
            webcam: webcam.unwrap_or_default(),
        }
    }

    pub(super) fn set_limits(&mut self, limits: VideoLimits) {
        if let Some(share) = &mut self.share {
            share.set_limits(limits);
        }
        if let Some(webcam) = &mut self.webcam {
            webcam.set_limits(limits);
        }
    }

    pub(super) fn want(&mut self, kind: VideoKind, wanted: WantedVersions) {
        if let Some(video) = self.video(kind) {
            video.want(wanted);
        }
    }

    /// The session is lost: both go on without it.
    pub(super) fn unplug(&mut self) {
        for video in self.videos() {
            video.unplug();
        }
    }

    pub(super) fn replace_source(&mut self, prepared: PreparedShare) -> Result<(), MediaError> {
        let share = self.share.as_mut().ok_or(MediaError::Stopped)?;
        share.replace(prepared)
    }

    pub(super) fn same_source(&self) -> Option<SameSource> {
        self.share.as_ref()?.same_source()
    }

    pub(super) fn shared_frames(&self) -> Option<LatestFrame> {
        self.share.as_ref().map(|share| share.video.shown())
    }

    pub(super) fn replace_camera(&mut self, camera: OpenCamera) -> Result<(), MediaError> {
        let webcam = self.webcam.as_mut().ok_or(MediaError::Stopped)?;
        webcam.replace(camera)
    }

    /// The webcam stops when dropped.
    pub(super) async fn stop(self) {
        if let Some(share) = self.share {
            share.stop().await;
        }
    }
}

/// Outgoing share and webcam whose session was lost: their captures go on,
/// nothing of them is encoded, until [`super::ScreenShare::resume`] (F476).
/// Dropped, they stop.
pub struct PausedVideos(pub(super) Box<SentVideos>);

impl PausedVideos {
    /// Stops the share alone; `None` if no video is left.
    pub async fn without_share(mut self) -> Option<Self> {
        if let Some(share) = self.0.share.take() {
            share.stop().await;
        }
        (!self.0.is_empty()).then_some(self)
    }

    /// Stops the webcam alone, camera included; `None` if no video is left.
    pub fn without_webcam(mut self) -> Option<Self> {
        self.0.webcam = None;
        (!self.0.is_empty()).then_some(self)
    }

    /// Same as [`super::ScreenShare::replace_source`], without a session.
    pub fn replace_source(&mut self, prepared: PreparedShare) -> Result<(), MediaError> {
        self.0.replace_source(prepared)
    }

    /// Same as [`super::ScreenShare::same_source`].
    pub fn same_source(&self) -> Option<SameSource> {
        self.0.same_source()
    }

    /// Same as [`super::ScreenShare::shared_frames`].
    pub fn shared_frames(&self) -> Option<LatestFrame> {
        self.0.shared_frames()
    }

    /// Same as [`super::ScreenShare::replace_camera`], without a session.
    pub fn replace_camera(&mut self, camera: OpenCamera) -> Result<(), MediaError> {
        self.0.replace_camera(camera)
    }

    /// Same as [`super::ScreenShare::lend_camera`].
    pub fn lend_camera(&mut self) -> Option<OpenCamera> {
        self.0.webcam.as_mut()?.lend_camera()
    }

    /// Same as [`super::ScreenShare::filmed_frames`].
    pub fn filmed_frames(&self) -> Option<LatestFrame> {
        self.0.webcam.as_ref().map(|webcam| webcam.video.shown())
    }

    /// Stops both for good, captures included.
    pub async fn stop(self) {
        self.0.stop().await;
    }
}

impl std::fmt::Debug for PausedVideos {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PausedVideos")
            .field("share", &self.0.share.is_some())
            .field("webcam", &self.0.webcam.is_some())
            .finish()
    }
}
