//! Share chain of a voice participant: their `screen` session, the
//! share they send and the one they watch (F117, F120–F123). Like
//! [`crate::VoiceSession`], it does not read the WebSocket: the caller
//! gives it each server message ([`ScreenShare::handle_server_message`])
//! and sends the offers it returns.
//!
//! Sequences (`docs/PROTOCOL.md`, "`screen` session"):
//!
//! - share: [`PreparedShare::start`], `start_share` with
//!   [`PreparedShare::source`] and [`PreparedShare::audio`], then, after
//!   the `ack`, [`ScreenShare::start_sharing`] and the returned offer;
//! - watch: [`ScreenShare::await_view`], `set_video_views` (list held by the
//!   caller), then, after the `ack`, [`ScreenShare::watch`] and the returned offer if
//!   there is one (no offer to switch from one share to another: the server
//!   changes the source of the tracks);
//! - each sent offer: [`ScreenShare::offer_sent`] with the identifier
//!   of its request, so that a server refusal cancels it instead of blocking
//!   the following ones.

use std::net::IpAddr;
use std::sync::Arc;

use disvoice_protocol::{
    ClientMessage, OfferSession, OfferedTracks, RequestId, ServerMessage, SessionDescription,
    UserId, VideoBitrate, VideoKind, VideoSlot, WantedVersions,
};
use tokio::sync::{mpsc, watch};

use super::MediaError;
use super::sender::{PreparedShare, SendState, ShareSender};
use super::share::{ScreenSignal, SignalContext};
use super::traits::VideoDecoder;
use super::viewer::{LatestFrame, ShareViewer};
use crate::voice::screen_transport::{
    ScreenOffer, ScreenSession, SenderSignals, TrackGroup, ViewerRoutes,
};
use crate::voice::{IncomingFrame, VoiceError};

/// `screen` session of a voice participant, and its shares.
pub struct ScreenShare {
    me: UserId,
    session: ScreenSession,
    sender: Option<ShareSender>,
    viewer: Option<(UserId, ShareViewer)>,
    /// Request of the offer awaiting its answer.
    offer: Option<RequestId>,
}

impl ScreenShare {
    /// Prepares the session on `local_ip` (local address towards the server,
    /// [`crate::Connection::local_addr`]) for user `me`. Nothing
    /// goes out before the first outgoing or watched share.
    pub async fn open(local_ip: IpAddr, me: UserId) -> Result<Self, MediaError> {
        let session = ScreenSession::start(local_ip).await?;
        Ok(Self {
            me,
            session,
            sender: None,
            viewer: None,
            offer: None,
        })
    }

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
        let signals = Arc::new(SenderSignals::new(VideoKind::Share, &wanted));
        let outlet = self.session.media_outlet(Arc::clone(&signals));
        let sender = ShareSender::start(prepared, outlet, cap, wanted)?;
        // The share is noted in progress only once its offer is made: on
        // failure, nothing stays plugged in.
        match plug(&self.session, signals, sender.desired_kbps()).await {
            Ok(offer) => {
                self.sender = Some(sender);
                Ok(offer)
            }
            Err(error) => {
                unplug(&self.session).await;
                sender.stop().await;
                Err(error)
            }
        }
    }

    /// Stops the outgoing share (capture and encoding). The `stop_share` is still
    /// to be sent by the caller if it is the origin.
    pub async fn stop_sharing(&mut self) {
        if let Some(sender) = self.sender.take() {
            unplug(&self.session).await;
            sender.stop().await;
        }
    }

    /// To call before a `set_video_views` that changes the watched video goes
    /// out. From here to [`Self::watch`], nothing that arrives is shown or
    /// played any more: the server changes the source of the tracks as soon as
    /// its request, and a frame of the new share must not pass for one of the
    /// old. If the server refuses, [`Self::watch`] resumes the old share, or
    /// [`Self::unwatch`] stops.
    pub async fn await_view(&mut self) -> Result<(), MediaError> {
        Ok(self.session.watch(None).await?)
    }

    /// Watches the share of `sharer`, decoded by `decoder`, sound played by the
    /// audio engine (`audio`: [`crate::VoiceLink::share`]). To call after
    /// the `ack` of `set_video_views`; replaces the watched share. Returns the offer to
    /// send if the receiving tracks are still missing.
    pub async fn watch(
        &mut self,
        sharer: UserId,
        decoder: Box<dyn VideoDecoder>,
        audio: mpsc::Sender<IncomingFrame>,
    ) -> Result<Option<ClientMessage>, MediaError> {
        self.unwatch().await;
        let (viewer, video) = ShareViewer::start(decoder, self.session.decoder_outlet())?;
        self.session
            .set_viewer(Some(ViewerRoutes { video, audio }))
            .await?;
        self.session.watch(Some(sharer)).await?;
        self.viewer = Some((sharer, viewer));
        offer(&self.session, TrackGroup::Received(VideoSlot::FIRST)).await
    }

    /// Watches nothing any more. The empty `set_video_views` is still to be sent
    /// by the caller if it is the origin.
    pub async fn unwatch(&mut self) {
        if let Some((_, viewer)) = self.viewer.take() {
            let _ = self.session.watch(None).await;
            // The session drops the decoder's queue: its thread stops.
            let _ = self.session.set_viewer(None).await;
            viewer.join().await;
        }
    }

    /// Watched share.
    pub fn watched(&self) -> Option<UserId> {
        self.viewer.as_ref().map(|(sharer, _)| *sharer)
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

    /// End of the outgoing share's source, if there is one: becomes `true`
    /// when the shared window closes or the screen disappears. The
    /// share is then to be stopped and announced (`stop_share`).
    pub fn source_ended(&self) -> Option<watch::Receiver<bool>> {
        self.sender.as_ref().map(ShareSender::ended)
    }

    /// The returned offer went out in request `request`: a server refusal
    /// of that request cancels it, and the next one goes out.
    pub fn offer_sent(&mut self, request: RequestId) {
        self.offer = Some(request);
    }

    /// Last decoded image of the watched share.
    pub fn frames(&self) -> Option<LatestFrame> {
        self.viewer.as_ref().map(|(_, viewer)| viewer.frames())
    }

    /// Follows the session state: `true` once established.
    pub fn connection_state(&self) -> watch::Receiver<bool> {
        self.session.connection_state()
    }

    /// Handles a server message if it concerns the share chain:
    /// SDP answer of the `screen` session, new ceiling, versions to send, end of the outgoing
    /// or watched share. Returns the next offer to send, if any.
    pub async fn handle_server_message(
        &mut self,
        message: &ServerMessage,
    ) -> Result<Option<ClientMessage>, MediaError> {
        let context = SignalContext {
            me: self.me,
            watched: self.watched(),
            offer: self.offer,
        };
        match ScreenSignal::from_message(message, &context) {
            Some(ScreenSignal::Answer(sdp)) => {
                self.offer = None;
                let next = self.session.accept_answer(sdp.into_inner()).await?;
                return offer_message(next);
            }
            Some(ScreenSignal::OfferRefused) => {
                tracing::info!("\"screen\" offer refused by the server");
                self.offer = None;
                let next = self.session.refused().await?;
                return offer_message(next);
            }
            Some(ScreenSignal::Cap(cap)) => {
                if let Some(sender) = &mut self.sender {
                    sender.set_cap(cap);
                    let desired = sender.desired_kbps();
                    self.session.desire(desired).await?;
                }
            }
            Some(ScreenSignal::Wanted(versions)) => {
                if let Some(sender) = &mut self.sender {
                    sender.want(versions);
                    let desired = sender.desired_kbps();
                    self.session.desire(desired).await?;
                }
            }
            Some(ScreenSignal::OwnShareEnded(reason)) => {
                tracing::info!("share stopped: {reason:?}");
                self.stop_sharing().await;
            }
            Some(ScreenSignal::WatchedShareEnded) => self.unwatch().await,
            None => {}
        }
        Ok(None)
    }

    /// Closes the session and stops the shares (the server also closes the
    /// session when one leaves voice).
    pub async fn close(mut self) {
        self.stop_sharing().await;
        self.unwatch().await;
        self.session.close().await;
    }

    /// Session lost under the chain (tests).
    #[cfg(test)]
    pub(crate) async fn lose_session(&self) {
        lose(&self.session).await;
    }

    /// Session, to cut it without holding the chain while waiting: the
    /// chain cannot be shared between threads (tests).
    #[cfg(test)]
    pub(crate) fn session(&self) -> &ScreenSession {
        &self.session
    }
}

/// Cuts the session under the chain (tests).
#[cfg(test)]
pub(crate) async fn lose(session: &ScreenSession) {
    session.shut_down().await;
}

/// Plugs an outgoing share into the session; returns the offer to send, if
/// its tracks are missing. Holds only the session while waiting, like
/// [`offer`].
async fn plug(
    session: &ScreenSession,
    signals: Arc<SenderSignals>,
    desired_kbps: u32,
) -> Result<Option<ClientMessage>, MediaError> {
    session.set_sender(Some(signals)).await?;
    session.desire(desired_kbps).await?;
    offer(session, TrackGroup::Sent(VideoKind::Share)).await
}

/// The session no longer sends anything nor looks for bandwidth.
async fn unplug(session: &ScreenSession) {
    let _ = session.set_sender(None).await;
    let _ = session.desire(0).await;
}

/// Offers the wanted tracks, if one is needed. Holds only the session
/// while waiting: the chain, which keeps sources not shareable
/// between threads, can live in a Tokio task.
async fn offer(
    session: &ScreenSession,
    tracks: TrackGroup,
) -> Result<Option<ClientMessage>, MediaError> {
    offer_message(session.want(tracks).await?)
}

impl std::fmt::Debug for ScreenShare {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ScreenShare")
            .field("me", &self.me)
            .field("sharing", &self.is_sharing())
            .field("watched", &self.watched())
            .finish_non_exhaustive()
    }
}

/// SDP offer of the `screen` session, with the role of its lines, as a
/// message.
fn offer_message(offer: Option<ScreenOffer>) -> Result<Option<ClientMessage>, MediaError> {
    offer
        .map(|ScreenOffer { sdp, tracks }| {
            let sdp = SessionDescription::new(sdp).map_err(VoiceError::sdp)?;
            let tracks = OfferedTracks::new(tracks).map_err(VoiceError::sdp)?;
            Ok(ClientMessage::SdpOffer {
                session: OfferSession::Screen { tracks },
                sdp,
            })
        })
        .transpose()
}
