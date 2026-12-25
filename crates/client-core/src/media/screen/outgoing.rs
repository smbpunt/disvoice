//! Outgoing share and webcam of a `screen` session: started at "Share",
//! replaced by another source or quality, stopped, and carried over to the next
//! session when this one is lost.

use std::sync::Arc;

use disvoice_protocol::{ClientMessage, VideoKind, VideoLimits, WantedVersions};
use tokio::sync::watch;

use super::sent::PausedVideos;
use super::{ScreenShare, offer};
use crate::media::sender::{Outgoing, ShareSender, WebcamSender};
use crate::media::{
    Demand, LatestFrame, MediaError, OpenCamera, PreparedShare, SameSource, SendState, VideoCodecs,
};
use crate::state::WantedOfMine;
use crate::voice::screen_transport::{ScreenSession, SenderSignals, TrackGroup};

impl ScreenShare {
    /// Links the started capture to the session, under the server's limits,
    /// for the versions `wanted` (last `video_versions_wanted` of this share: it
    /// may arrive before this call). To call after the `ack` of `start_share`;
    /// returns the offer to send, if there is one.
    pub async fn start_sharing(
        &mut self,
        prepared: PreparedShare,
        limits: VideoLimits,
        wanted: WantedVersions,
    ) -> Result<Option<ClientMessage>, MediaError> {
        if self.sent.share.is_some() {
            return Err(MediaError::AlreadySharing);
        }
        let sender = ShareSender::start(prepared, limits, wanted)?;
        let sender = self.sent.share.insert(sender);
        let signals = link(&self.session, &mut sender.video);
        let demand = self.sent.demand();
        let plugged = plug(&self.session, vec![signals], demand).await;
        // On failure, nothing stays plugged in.
        if plugged.is_err() {
            self.stop_sharing().await;
        }
        plugged
    }

    /// Webcam on, with a camera already in its preview, under the server's
    /// limits, for the versions `wanted`. To call after the `ack` of
    /// `start_webcam`; returns the offer to send, if there is one. If the
    /// session is lost, the webcam stays, to go on with the next one (F476,
    /// [`Self::close_keeping_videos`]); on another failure, its camera is
    /// released.
    pub async fn start_webcam(
        &mut self,
        camera: OpenCamera,
        codecs: Arc<dyn VideoCodecs>,
        limits: VideoLimits,
        wanted: WantedVersions,
    ) -> Result<Option<ClientMessage>, MediaError> {
        if self.sent.webcam.is_some() {
            return Err(MediaError::AlreadySharing);
        }
        let sender = WebcamSender::start(camera, codecs, limits, wanted)?;
        let sender = self.sent.webcam.insert(sender);
        let signals = link(&self.session, &mut sender.video);
        plug(&self.session, vec![signals], self.sent.demand()).await
    }

    /// Resumes on this session the videos whose session was lost, with the
    /// limits and the versions as they are now; returns the offer to send. If
    /// this session is lost as well, they are given back.
    pub async fn resume(
        &mut self,
        PausedVideos(mut sent): PausedVideos,
        limits: VideoLimits,
        wanted: WantedOfMine,
    ) -> Result<Option<ClientMessage>, (PausedVideos, MediaError)> {
        if !self.sent.is_empty() {
            return Err((PausedVideos(sent), MediaError::AlreadySharing));
        }
        sent.set_limits(limits);
        sent.want(VideoKind::Share, wanted.share);
        sent.want(VideoKind::Webcam, wanted.webcam);
        let signals = sent.videos().map(|video| link(&self.session, video));
        let signals = signals.collect();
        match plug(&self.session, signals, sent.demand()).await {
            Ok(offer) => {
                self.sent = *sent;
                Ok(offer)
            }
            Err(error) => {
                sent.unplug();
                unplug(&self.session, VideoKind::Share, Demand::default()).await;
                unplug(&self.session, VideoKind::Webcam, Demand::default()).await;
                Err((PausedVideos(sent), error))
            }
        }
    }

    /// "Share" on another source, or on the same one in another quality:
    /// it replaces the one in progress, whose images and sound stop at once
    /// (F456, F486). To call after the `ack` of `update_share`. The viewers
    /// and the session have nothing to do. If the new source has stopped in
    /// the meantime, the old one goes on and the error says so: the server is
    /// then to be told of the old one again.
    pub async fn replace_source(&mut self, prepared: PreparedShare) -> Result<(), MediaError> {
        self.sent.replace_source(prepared)?;
        self.desire_again().await;
        Ok(())
    }

    /// The shared source, to prepare it again in another quality
    /// ([`PreparedShare::start_again`]); the current capture goes on.
    pub fn same_source(&self) -> Option<SameSource> {
        self.sent.same_source()
    }

    /// "Share" on another camera while the webcam is on, or return of the one
    /// lent by [`Self::lend_camera`]: it replaces the previous one, which is
    /// released, and nothing of the previous one goes out any more. The server
    /// and the viewers have nothing to do. If the new camera went away in the
    /// meantime, the previous one goes on.
    pub async fn replace_camera(&mut self, camera: OpenCamera) -> Result<(), MediaError> {
        self.sent.replace_camera(camera)?;
        self.desire_again().await;
        Ok(())
    }

    /// The camera that films for the channel, to read it in another definition
    /// ([`super::super::Cameras::retune`]) and give it back
    /// ([`Self::replace_camera`]): the last image goes on meanwhile.
    pub fn lend_camera(&mut self) -> Option<OpenCamera> {
        self.sent.webcam.as_mut()?.lend_camera()
    }

    /// Stops the outgoing share (capture and encoding). The `stop_share` is still
    /// to be sent by the caller if it is the origin.
    pub async fn stop_sharing(&mut self) {
        if let Some(sender) = self.sent.share.take() {
            unplug(&self.session, VideoKind::Share, self.sent.demand()).await;
            sender.stop().await;
        }
    }

    /// Stops the webcam, the share going on: nothing more of it goes out, and
    /// its camera is released in the background. The `stop_webcam` is still to
    /// be sent by the caller if it is the origin.
    pub async fn stop_webcam(&mut self) {
        if self.sent.webcam.take().is_some() {
            unplug(&self.session, VideoKind::Webcam, self.sent.demand()).await;
        }
    }

    /// Is a share going out?
    pub fn is_sharing(&self) -> bool {
        self.sent.share.is_some()
    }

    /// Is the webcam on?
    pub fn is_filming(&self) -> bool {
        self.sent.webcam.is_some()
    }

    /// State of the outgoing share, if there is one: it goes out, or its key frames
    /// are too big for the server's ceiling (F125) even at the
    /// lowest bitrate.
    pub fn send_state(&self) -> Option<SendState> {
        self.sent.share.as_ref().map(|share| share.video.state())
    }

    /// Same for the webcam (F473).
    pub fn webcam_state(&self) -> Option<SendState> {
        self.sent.webcam.as_ref().map(|webcam| webcam.video.state())
    }

    /// Image of my own share, as captured here: it does not come back from the
    /// server (F459). Goes on with the next source.
    pub fn shared_frames(&self) -> Option<LatestFrame> {
        self.sent.shared_frames()
    }

    /// Image of my own webcam, as captured here, not mirrored. Goes on with
    /// the next camera.
    pub fn filmed_frames(&self) -> Option<LatestFrame> {
        self.sent.webcam.as_ref().map(|webcam| webcam.video.shown())
    }

    /// End of the outgoing share's source, if there is one: becomes `true`
    /// when the shared window closes or the screen disappears. The
    /// share is then to be stopped and announced (`stop_share`).
    pub fn source_ended(&self) -> Option<watch::Receiver<bool>> {
        self.sent.share.as_ref().map(|share| share.video.ended())
    }

    /// Same for the camera of the webcam, unplugged or taken away.
    pub fn camera_ended(&self) -> Option<watch::Receiver<bool>> {
        self.sent.webcam.as_ref().map(|webcam| webcam.video.ended())
    }

    /// The session is lost: closes it and gives back the outgoing videos, whose
    /// captures go on, for the next session (F476).
    pub async fn close_keeping_videos(mut self) -> Option<PausedVideos> {
        let mut sent = std::mem::take(&mut self.sent);
        sent.unplug();
        self.close().await;
        (!sent.is_empty()).then(|| PausedVideos(Box::new(sent)))
    }

    /// What goes out has changed: a session lost right now says so by itself,
    /// and the videos resume on the next one.
    pub(super) async fn desire_again(&mut self) {
        let demand = self.sent.demand();
        let _ = self.session.desire(demand).await;
    }
}

/// Makes a video send to this session; returns what the session tells it.
fn link(session: &ScreenSession, video: &mut Outgoing) -> Arc<SenderSignals> {
    let bell = Arc::clone(video.bell());
    let signals = Arc::new(SenderSignals::new(video.kind(), video.wanted(), bell));
    video.plug(session.media_outlet(Arc::clone(&signals)));
    signals
}

/// Plugs these videos into a session; returns the offer to send, if their
/// tracks are missing. Holds only the session while waiting, like [`offer`].
async fn plug(
    session: &ScreenSession,
    videos: Vec<Arc<SenderSignals>>,
    demand: Demand,
) -> Result<Option<ClientMessage>, MediaError> {
    let tracks = videos.iter().map(|video| TrackGroup::Sent(video.kind()));
    let tracks = tracks.collect();
    for signals in videos {
        session.set_sender(signals.kind(), Some(signals)).await?;
    }
    session.desire(demand).await?;
    offer(session, tracks).await
}

/// The session no longer sends this video, nor looks for bandwidth for it:
/// `left` is what the others need.
async fn unplug(session: &ScreenSession, kind: VideoKind, left: Demand) {
    let _ = session.set_sender(kind, None).await;
    let _ = session.desire(left).await;
}
