//! Share chain of a voice participant: their `screen` session, the
//! share and the webcam they send and the videos they watch (F117, F120–F123,
//! F457, F461). Like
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
//! - webcam (F471): [`super::Cameras::open`] for the preview, `start_webcam`,
//!   then, after the `ack`, [`ScreenShare::start_webcam`] with the same camera
//!   and the returned offer; [`ScreenShare::replace_camera`] for another one,
//!   without a word to the server;
//! - session lost during a share or a webcam (F476):
//!   [`ScreenShare::close_keeping_videos`], then [`ScreenShare::resume`] on the
//!   next session;
//! - watch: [`ScreenShare::receive`] with the whole list of views, then
//!   `set_video_views` with the same list, then [`ScreenShare::offer_views`]
//!   (nothing to offer to switch from one video to another: the server changes
//!   the source of the tracks); [`ScreenShare::decode`] for each video added,
//!   once its decoder is open;
//! - each sent offer: [`ScreenShare::offer_sent`] with the identifier
//!   of its request, so that a server refusal cancels it instead of blocking
//!   the following ones.

use std::net::IpAddr;

use disvoice_protocol::{
    ClientMessage, OfferSession, OfferedTracks, RequestId, ServerMessage, SessionDescription,
    UserId, VideoKind,
};
use tokio::sync::watch;

use super::MediaError;
use super::share::{ScreenSignal, SignalContext};
use super::views::VideoId;
use crate::voice::VoiceError;
use crate::voice::screen_transport::{ScreenOffer, ScreenSession, TrackGroup};

mod outgoing;
mod sent;
mod watched;

pub use sent::PausedVideos;
use sent::SentVideos;
use watched::WatchedVideos;

/// `screen` session of a voice participant, and its shares.
pub struct ScreenShare {
    me: UserId,
    session: ScreenSession,
    sent: SentVideos,
    watched: WatchedVideos,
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
            sent: SentVideos::default(),
            watched: WatchedVideos::new(),
            offer: None,
        })
    }

    /// The returned offer went out in request `request`: a server refusal
    /// of that request cancels it, and the next one goes out.
    pub fn offer_sent(&mut self, request: RequestId) {
        self.offer = Some(request);
    }

    /// Follows the session state: `true` once established.
    pub fn connection_state(&self) -> watch::Receiver<bool> {
        self.session.connection_state()
    }

    /// Handles a server message if it concerns the share chain:
    /// SDP answer of the `screen` session, new limits, versions to send, end of the
    /// outgoing share, of the webcam or of a watched video. Returns the next offer to send, if any.
    pub async fn handle_server_message(
        &mut self,
        message: &ServerMessage,
    ) -> Result<Option<ClientMessage>, MediaError> {
        let watched: Vec<_> = self
            .videos()
            .iter()
            .map(|(view, _)| VideoId::of(view))
            .collect();
        let context = SignalContext {
            me: self.me,
            watched: &watched,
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
            Some(ScreenSignal::Limits(limits)) => {
                self.sent.set_limits(limits);
                self.desire_again().await;
            }
            Some(ScreenSignal::Wanted(kind, versions)) => {
                self.sent.want(kind, versions);
                self.desire_again().await;
            }
            Some(ScreenSignal::OwnEnded(kind, reason)) => {
                tracing::info!("{kind:?} stopped: {reason:?}");
                match kind {
                    VideoKind::Share => self.stop_sharing().await,
                    VideoKind::Webcam => self.stop_webcam().await,
                }
            }
            Some(ScreenSignal::WatchedEnded(video)) => self.video_ended(video).await?,
            None => {}
        }
        Ok(None)
    }

    /// Closes the session and stops the videos (the server also closes the
    /// session when one leaves voice).
    pub async fn close(mut self) {
        self.stop_sharing().await;
        self.stop_webcam().await;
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
pub(crate) async fn offer(
    session: &ScreenSession,
    tracks: Vec<TrackGroup>,
) -> Result<Option<ClientMessage>, MediaError> {
    offer_message(session.want(tracks).await?)
}

impl std::fmt::Debug for ScreenShare {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ScreenShare")
            .field("me", &self.me)
            .field("sharing", &self.is_sharing())
            .field("filming", &self.is_filming())
            .field("watched", &self.watched.len())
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
