//! Outgoing share of a `screen` session: started at "Share", replaced by
//! another source or quality, stopped, and carried over to the next session when
//! this one is lost.

use std::sync::Arc;

use disvoice_protocol::{ClientMessage, VideoBitrate, VideoKind, WantedVersions};
use tokio::sync::watch;

use super::{ScreenShare, offer};
use crate::media::sender::ShareSender;
use crate::media::{LatestFrame, MediaError, PreparedShare, SameSource, SendState};
use crate::voice::screen_transport::{ScreenSession, SenderSignals, TrackGroup};

/// Outgoing share whose session was lost: its capture goes on, nothing of it
/// is encoded, until [`ScreenShare::resume_sharing`] (F476). Dropped, it stops.
pub struct PausedShare(Box<ShareSender>);

impl PausedShare {
    /// Stops the share for good, capture included.
    pub async fn stop(self) {
        self.0.stop().await;
    }
}

impl std::fmt::Debug for PausedShare {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("PausedShare")
    }
}

impl ScreenShare {
    /// Links the started capture to the session, under the server's ceiling `cap`
    /// (`share_bitrate` of its limits), for the versions `wanted` (last
    /// `video_versions_wanted` of this share: it may arrive before this call).
    /// To call after the `ack` of `start_share`; returns the offer to send, if
    /// there is one.
    pub async fn start_sharing(
        &mut self,
        prepared: PreparedShare,
        cap: VideoBitrate,
        wanted: WantedVersions,
    ) -> Result<Option<ClientMessage>, MediaError> {
        if self.sender.is_some() {
            return Err(MediaError::AlreadySharing);
        }
        let mut sender = ShareSender::start(prepared, cap, wanted)?;
        // The share is noted in progress only once its offer is made: on
        // failure, nothing stays plugged in.
        match plug(&self.session, &mut sender).await {
            Ok(offer) => {
                self.sender = Some(sender);
                Ok(offer)
            }
            Err(error) => {
                sender.stop().await;
                Err(error)
            }
        }
    }

    /// Resumes on this session a share whose session was lost, with the
    /// ceiling and the versions as they are now; returns the offer to send.
    /// If this session is lost as well, the share is given back.
    pub async fn resume_sharing(
        &mut self,
        PausedShare(mut sender): PausedShare,
        cap: VideoBitrate,
        wanted: WantedVersions,
    ) -> Result<Option<ClientMessage>, (PausedShare, MediaError)> {
        if self.sender.is_some() {
            return Err((PausedShare(sender), MediaError::AlreadySharing));
        }
        sender.set_cap(cap);
        sender.want(wanted);
        match plug(&self.session, &mut sender).await {
            Ok(offer) => {
                self.sender = Some(*sender);
                Ok(offer)
            }
            Err(error) => Err((PausedShare(sender), error)),
        }
    }

    /// "Share" on another source, or on the same one in another quality:
    /// it replaces the one in progress, whose images and sound stop at once
    /// (F456, F486). To call after the `ack` of `update_share`. The viewers
    /// and the session have nothing to do. If the new source has stopped in
    /// the meantime, the old one goes on and the error says so: the server is
    /// then to be told of the old one again.
    pub async fn replace_source(&mut self, prepared: PreparedShare) -> Result<(), MediaError> {
        let sender = self.sender.as_mut().ok_or(MediaError::Stopped)?;
        sender.replace(prepared)?;
        // The new source is shared from here on: a session lost right now says
        // so by itself, and the share resumes on the next one.
        let _ = self.session.desire(sender.desired_kbps()).await;
        Ok(())
    }

    /// The shared source, to prepare it again in another quality
    /// ([`PreparedShare::start_again`]); the current capture goes on.
    pub fn same_source(&self) -> Option<SameSource> {
        self.sender.as_ref().and_then(ShareSender::same_source)
    }

    /// Stops the outgoing share (capture and encoding). The `stop_share` is still
    /// to be sent by the caller if it is the origin.
    pub async fn stop_sharing(&mut self) {
        if let Some(sender) = self.sender.take() {
            unplug(&self.session).await;
            sender.stop().await;
        }
    }

    /// Is a share going out?
    pub fn is_sharing(&self) -> bool {
        self.sender.is_some()
    }

    /// State of the outgoing share, if there is one: it goes out, or its key frames
    /// are too big for the server's ceiling (F125) even at the
    /// lowest bitrate.
    pub fn send_state(&self) -> Option<SendState> {
        self.sender.as_ref().map(ShareSender::state)
    }

    /// Image of my own share, as captured here, at the size sent: it does not
    /// come back from the server (F459). Goes on with the next source.
    pub fn shared_frames(&self) -> Option<LatestFrame> {
        self.sender.as_ref().map(ShareSender::shown)
    }

    /// End of the outgoing share's source, if there is one: becomes `true`
    /// when the shared window closes or the screen disappears. The
    /// share is then to be stopped and announced (`stop_share`).
    pub fn source_ended(&self) -> Option<watch::Receiver<bool>> {
        self.sender.as_ref().map(ShareSender::ended)
    }

    /// The session is lost: closes it and gives back the outgoing share, whose
    /// capture goes on, for the next session (F476).
    pub async fn close_keeping_share(mut self) -> Option<PausedShare> {
        let paused = self.sender.take().map(|mut sender| {
            sender.unplug();
            PausedShare(Box::new(sender))
        });
        self.close().await;
        paused
    }
}

/// Plugs a share into a session; returns the offer to send, if its tracks
/// are missing. On failure, nothing stays plugged in. Holds only the session
/// while waiting, like [`offer`].
async fn plug(
    session: &ScreenSession,
    sender: &mut ShareSender,
) -> Result<Option<ClientMessage>, MediaError> {
    let bell = Arc::clone(sender.bell());
    let signals = Arc::new(SenderSignals::new(VideoKind::Share, sender.wanted(), bell));
    sender.plug(session.media_outlet(Arc::clone(&signals)));
    let plugged = offer_share(session, signals, sender.desired_kbps()).await;
    if plugged.is_err() {
        sender.unplug();
        unplug(session).await;
    }
    plugged
}

async fn offer_share(
    session: &ScreenSession,
    signals: Arc<SenderSignals>,
    desired_kbps: u32,
) -> Result<Option<ClientMessage>, MediaError> {
    session.set_sender(Some(signals)).await?;
    session.desire(desired_kbps).await?;
    offer(session, vec![TrackGroup::Sent(VideoKind::Share)]).await
}

/// The session no longer sends anything nor looks for bandwidth.
async fn unplug(session: &ScreenSession) {
    let _ = session.set_sender(None).await;
    let _ = session.desire(0).await;
}
