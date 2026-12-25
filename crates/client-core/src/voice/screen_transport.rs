//! Client `screen` session (F117, F120, F122): a second str0m `Rtc`, on
//! its own UDP socket (the server routes the first STUN of an address by
//! its `ufrag`, one socket per session), in its own task. It carries the
//! outgoing share (H.264 video 108 and its RTX 109 in two versions, stereo Opus
//! sound), the webcam (two versions as well) and the videos being watched: a receiving video track per slot, and a
//! receiving audio track for those of the shares. The server changes the
//! source of a slot without renegotiating, and marks what it sends there with
//! the number of the view ([`mark`]).
//!
//! All offers come from the client (`docs/PROTOCOL.md`, "`screen`
//! session"): a track added while an offer awaits its answer
//! goes in the next offer, sent with that answer. An offer refused
//! by the server is cancelled: the next one goes out (rules in
//! [`tracks::Negotiation`]).
//!
//! Dropped without [`ScreenSession::close`], the session stops anyway:
//! the task is interrupted, which closes the socket and drops the `Rtc` (with no
//! DTLS end); the decoding threads see the session closed and stop. The
//! encoding threads belong to the outgoing video, which outlives the session: it
//! unplugs them, or stops them.
//!
//! The decisions (key frame requested, frame to decode) come from
//! [`crate::media::share`]; the task only applies them. The
//! encoding threads and the decoding threads never wait for it: they pass it
//! media and orders without waiting, and it answers them through atomics and a
//! bounded queue. The orders have a queue of their own: a burst of frames
//! neither delays nor loses them.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{OfferedTrack, VideoKind, VideoSlot, VideoViews, ViewMark};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use super::{IncomingFrame, VoiceError};
use crate::media::Demand;

mod bell;
mod mark;
mod outgoing;
mod reception;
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

/// Pending orders: a few per change of share, one per decoder opened.
const ORDER_CAPACITY: usize = 32;

/// A view of the list: its slot, and its mark.
pub(crate) type ViewKey = (VideoSlot, ViewMark);

/// Received frame, to decode.
#[derive(Debug)]
pub(crate) struct ReceivedVideo {
    pub(crate) data: Arc<[u8]>,
    /// RTP timestamp, converted to a duration.
    pub(crate) timestamp: Duration,
}

/// Where what is received from a watched video goes.
#[derive(Debug)]
pub(crate) struct ViewerRoutes {
    /// Queue of the decoding thread; when full, the frame is lost.
    pub(crate) video: std::sync::mpsc::SyncSender<ReceivedVideo>,
    /// Its sound if it is a share, towards the audio engine.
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
    /// Outgoing video of this kind: signals of its encoding threads, or its
    /// end.
    Sender(VideoKind, Option<Arc<SenderSignals>>),
    /// What one would like to send.
    Desire(Demand),
    /// Views to receive, and no other.
    Receive(VideoViews),
    /// The decoder of a view is open.
    Decoder(ViewKey, ViewerRoutes),
    /// The decoding thread of a view could not decode a frame.
    DecodeFailed(ViewKey),
    /// Closing, with the DTLS end.
    Close,
}

/// Way of the decoding thread of a view to the session, without waiting.
#[derive(Debug, Clone)]
pub(crate) struct DecoderOutlet {
    orders: mpsc::Sender<Order>,
    view: ViewKey,
}

impl DecoderOutlet {
    /// A frame could not be decoded.
    pub(crate) fn decode_failed(&self) {
        // No room: the next frame, undecodable too, will say it again.
        let _ = self.orders.try_send(Order::DecodeFailed(self.view));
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
    pub(crate) async fn want(
        &self,
        tracks: Vec<TrackGroup>,
    ) -> Result<Option<ScreenOffer>, VoiceError> {
        self.ask(|reply| Order::Want(tracks, reply)).await
    }

    /// The server refused the pending offer: it is cancelled. Returns
    /// the next offer if tracks were requested since.
    pub(crate) async fn refused(&self) -> Result<Option<ScreenOffer>, VoiceError> {
        self.ask(Order::Refused).await
    }

    /// Plugs (or unplugs) the encoding threads of the outgoing share, or of
    /// the webcam.
    pub(crate) async fn set_sender(
        &self,
        kind: VideoKind,
        signals: Option<Arc<SenderSignals>>,
    ) -> Result<(), VoiceError> {
        self.order(Order::Sender(kind, signals)).await
    }

    /// Everything one would like to send: the session looks for a link that
    /// carries it, and shares it out.
    pub(crate) async fn desire(&self, demand: Demand) -> Result<(), VoiceError> {
        self.order(Order::Desire(demand)).await
    }

    /// Views to receive from now on, and no other: what arrives for another,
    /// or without its mark, is thrown away. A view that stays is not
    /// interrupted; the decoders of those that go away are dropped.
    pub(crate) async fn receive(&self, views: VideoViews) -> Result<(), VoiceError> {
        self.order(Order::Receive(views)).await
    }

    /// Plugs the decoding thread of a view and the audio engine; without
    /// effect if the view is gone.
    pub(crate) async fn plug_decoder(
        &self,
        view: ViewKey,
        routes: ViewerRoutes,
    ) -> Result<(), VoiceError> {
        self.order(Order::Decoder(view, routes)).await
    }

    /// Sending the media of one outgoing video, without waiting.
    pub(crate) fn media_outlet(&self, signals: Arc<SenderSignals>) -> MediaOutlet {
        MediaOutlet::new(self.media.clone(), signals)
    }

    /// Way of the decoding thread of a view to the session.
    pub(crate) fn decoder_outlet(&self, view: ViewKey) -> DecoderOutlet {
        DecoderOutlet {
            orders: self.orders.clone(),
            view,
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
