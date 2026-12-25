//! Client `screen` session (F117, F120, F122): a second str0m `Rtc`, on
//! its own UDP socket (the server routes the first STUN of an address by
//! its `ufrag`, one socket per session), in its own task. It carries the
//! outgoing share (H.264 video 108 and its RTX 109 in two versions, stereo Opus
//! sound) and the one being watched (a receiving video track and a receiving
//! audio track, fixed: the server changes their source without
//! renegotiating).
//!
//! All offers come from the client (`docs/PROTOCOL.md`, "`screen`
//! session"): a track added while an offer awaits its answer
//! goes in the next offer, sent with that answer. An offer refused
//! by the server is cancelled: the next one goes out (rules in
//! [`tracks::Negotiation`]).
//!
//! Dropped without [`ScreenSession::close`], the session stops anyway:
//! the task is interrupted, which closes the socket and drops the `Rtc` (with no
//! DTLS end); the decoding thread sees the session closed and stops. The
//! encoding threads belong to the share, which outlives the session: it
//! unplugs them, or stops them.
//!
//! The decisions (key frame requested, frame to decode) come from
//! [`crate::media::share`]; the task only applies them. The
//! encoding threads and the decoding thread never wait for it: they pass it
//! media and orders without waiting, and it answers them through atomics and a
//! bounded queue. The orders have a queue of their own: a burst of frames
//! neither delays nor loses them.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::OfferedTrack;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use super::{IncomingFrame, VoiceError};

mod bell;
mod outgoing;
mod tracks;
mod transport;
mod uplink;

pub(crate) use bell::Bell;
use outgoing::Media;
#[cfg(test)]
pub(crate) use outgoing::fake;
pub(crate) use outgoing::{MediaOutlet, SenderSignals};
pub(crate) use tracks::TrackGroup;
use transport::Transport;

/// Pending media: one second of frames and sound.
const MEDIA_CAPACITY: usize = 128;

/// Pending orders: a few per change of share or of view.
const ORDER_CAPACITY: usize = 32;

/// Received frame, to decode.
#[derive(Debug)]
pub(crate) struct ReceivedVideo {
    pub(crate) data: Arc<[u8]>,
    /// RTP timestamp, converted to a duration.
    pub(crate) timestamp: Duration,
}

/// Where what is received from the watched share goes.
#[derive(Debug)]
pub(crate) struct ViewerRoutes {
    /// Queue of the decoding thread; when full, the frame is lost.
    pub(crate) video: std::sync::mpsc::SyncSender<ReceivedVideo>,
    /// Share sound, towards the audio engine.
    pub(crate) audio: mpsc::Sender<IncomingFrame>,
}

/// Offer to send: its SDP, and the role of each of its active lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScreenOffer {
    pub(crate) sdp: String,
    pub(crate) tracks: Vec<OfferedTrack>,
}

/// Task's response to an order: the offer to send, if there is one.
type Reply = oneshot::Sender<Result<Option<ScreenOffer>, VoiceError>>;

/// Order passed to the task.
enum Order {
    /// Server answer to the current offer; returns the next offer if
    /// tracks remain to add.
    Answer(String, Reply),
    /// Wanted tracks; returns an offer if renegotiation is needed now.
    Want(Vec<TrackGroup>, Reply),
    /// The server refused the pending offer; returns the next offer if
    /// tracks were requested since.
    Refused(Reply),
    /// Outgoing share: signals of its encoding threads, or end of the share.
    Sender(Option<Arc<SenderSignals>>),
    /// Bitrate one would like to send, in kbit/s.
    Desire(u32),
    /// Viewer routes (decoding thread, audio engine).
    Viewer(Option<ViewerRoutes>),
    /// Watched sharer, or nothing any more.
    Watch(Option<disvoice_protocol::UserId>),
    /// The decoding thread could not decode a frame.
    DecodeFailed,
    /// Closing, with the DTLS end.
    Close,
}

/// Way of the decoding thread to the session, without waiting.
#[derive(Debug, Clone)]
pub(crate) struct DecoderOutlet {
    orders: mpsc::Sender<Order>,
}

impl DecoderOutlet {
    /// A frame could not be decoded.
    pub(crate) fn decode_failed(&self) {
        // No room: the next frame, undecodable too, will say it again.
        let _ = self.orders.try_send(Order::DecodeFailed);
    }
}

impl Drop for ScreenSession {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

impl std::fmt::Debug for Order {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Order")
    }
}

/// `screen` session open to the server's screen relay.
pub(crate) struct ScreenSession {
    orders: mpsc::Sender<Order>,
    media: mpsc::Sender<Media>,
    connected: watch::Receiver<bool>,
    /// Session task; `None` once closed.
    task: Option<JoinHandle<()>>,
}

impl ScreenSession {
    /// Prepares the session on `local_ip` (local address towards the server),
    /// with no track: the first offer comes with the first wanted track
    /// ([`Self::want`]).
    pub(crate) async fn start(local_ip: IpAddr) -> Result<Self, VoiceError> {
        let socket = UdpSocket::bind((local_ip, 0)).await?;
        let (connected_tx, connected) = watch::channel(false);
        let transport = Transport::new(socket, connected_tx)?;
        let (orders, received) = mpsc::channel(ORDER_CAPACITY);
        let (media, queued) = mpsc::channel(MEDIA_CAPACITY);
        let task = tokio::spawn(transport.run(received, queued));
        Ok(Self {
            orders,
            media,
            connected,
            task: Some(task),
        })
    }

    /// Server answer; returns the next offer if tracks remain to
    /// add.
    pub(crate) async fn accept_answer(
        &self,
        sdp: String,
    ) -> Result<Option<ScreenOffer>, VoiceError> {
        self.ask(|reply| Order::Answer(sdp, reply)).await
    }

    /// Adds these tracks if they are missing; returns the offer to send, or
    /// `None` if nothing is missing or if an offer already awaits its answer.
    pub(crate) async fn want(&self, tracks: TrackGroup) -> Result<Option<ScreenOffer>, VoiceError> {
        self.ask(|reply| Order::Want(vec![tracks], reply)).await
    }

    /// The server refused the pending offer: it is cancelled. Returns
    /// the next offer if tracks were requested since.
    pub(crate) async fn refused(&self) -> Result<Option<ScreenOffer>, VoiceError> {
        self.ask(Order::Refused).await
    }

    /// Plugs (or unplugs) the encoding threads of the outgoing share.
    pub(crate) async fn set_sender(
        &self,
        signals: Option<Arc<SenderSignals>>,
    ) -> Result<(), VoiceError> {
        self.order(Order::Sender(signals)).await
    }

    /// Everything one would like to send, in kbit/s: the session looks for a
    /// link that carries it.
    pub(crate) async fn desire(&self, kbps: u32) -> Result<(), VoiceError> {
        self.order(Order::Desire(kbps)).await
    }

    /// Plugs (or unplugs) the decoding thread and the audio engine.
    pub(crate) async fn set_viewer(&self, routes: Option<ViewerRoutes>) -> Result<(), VoiceError> {
        self.order(Order::Viewer(routes)).await
    }

    /// Watched share: nothing is decoded before its next key frame.
    pub(crate) async fn watch(
        &self,
        sharer: Option<disvoice_protocol::UserId>,
    ) -> Result<(), VoiceError> {
        self.order(Order::Watch(sharer)).await
    }

    /// Sending the media of one outgoing video, without waiting.
    pub(crate) fn media_outlet(&self, signals: Arc<SenderSignals>) -> MediaOutlet {
        MediaOutlet::new(self.media.clone(), signals)
    }

    /// Way of a decoding thread to the session.
    pub(crate) fn decoder_outlet(&self) -> DecoderOutlet {
        DecoderOutlet {
            orders: self.orders.clone(),
        }
    }

    /// Follows the session state: `true` once established.
    pub(crate) fn connection_state(&self) -> watch::Receiver<bool> {
        self.connected.clone()
    }

    /// Stops the session task without dropping it: the following
    /// orders fail (tests of a lost session).
    #[cfg(test)]
    pub(crate) async fn shut_down(&self) {
        let _ = self.orders.send(Order::Close).await;
        self.orders.closed().await;
    }

    /// Closes the session (DTLS end sent to the server).
    pub(crate) async fn close(mut self) {
        let _ = self.orders.send(Order::Close).await;
        if let Some(task) = self.task.take()
            && let Err(error) = task.await
        {
            tracing::warn!("\"screen\" session stopped: {error}");
        }
    }

    /// Order that waits for an offer in return.
    async fn ask(
        &self,
        order: impl FnOnce(Reply) -> Order,
    ) -> Result<Option<ScreenOffer>, VoiceError> {
        let (reply, done) = oneshot::channel();
        self.order(order(reply)).await?;
        done.await.map_err(|_| VoiceError::Closed)?
    }

    async fn order(&self, order: Order) -> Result<(), VoiceError> {
        self.orders
            .send(order)
            .await
            .map_err(|_| VoiceError::Closed)
    }
}
