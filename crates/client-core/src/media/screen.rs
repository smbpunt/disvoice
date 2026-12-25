//! Share chain of a voice participant: their `screen` session, the
//! share they send and the one they watch (F117, F120–F123). Like
//! [`crate::VoiceSession`], it does not read the WebSocket: the caller
//! gives it each server message ([`ScreenShare::handle_server_message`])
//! and sends the offers it returns.
//!
//! Sequences (`docs/PROTOCOL.md`, "`screen` session"):
//!
//! - share: [`super::PreparedShare::start`], `start_share` with
//!   [`super::PreparedShare::source`] and [`super::PreparedShare::audio`], then, after
//!   the `ack`, [`ScreenShare::start_sharing`] and the returned offer;
//! - another source or quality during a share (F456): [`super::PreparedShare::start`]
//!   or [`super::PreparedShare::start_again`] ([`ScreenShare::same_source`]), seen in
//!   its preview, then, at "Share", `update_share` and, after the `ack`,
//!   [`ScreenShare::replace_source`]; no offer;
//! - session lost during a share (F476): [`ScreenShare::close_keeping_share`],
//!   then [`ScreenShare::resume_sharing`] on the next session;
//! - watch: [`ScreenShare::await_view`], `set_video_views` (list held by the
//!   caller), then, after the `ack`, [`ScreenShare::watch`] and the returned offer if
//!   there is one (no offer to switch from one share to another: the server
//!   changes the source of the tracks);
//! - each sent offer: [`ScreenShare::offer_sent`] with the identifier
//!   of its request, so that a server refusal cancels it instead of blocking
//!   the following ones.

use std::net::IpAddr;

use disvoice_protocol::{
    ClientMessage, OfferSession, OfferedTracks, RequestId, ServerMessage, SessionDescription,
    UserId, VideoSlot,
};
use tokio::sync::{mpsc, watch};

use super::MediaError;
use super::sender::ShareSender;
use super::share::{ScreenSignal, SignalContext};
use super::traits::VideoDecoder;
use super::viewer::{LatestFrame, ShareViewer};
use crate::voice::screen_transport::{ScreenOffer, ScreenSession, TrackGroup, ViewerRoutes};
use crate::voice::{IncomingFrame, VoiceError};

mod outgoing;

pub use outgoing::PausedShare;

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
