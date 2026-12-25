//! Synthetic client of the `screen` session (load test, F117, F461, F470):
//! one str0m client per person, on its own UDP socket, in its own task. It
//! sends any number of videos (a share with its sound, a webcam) and receives
//! any number of views.
//!
//! - Sent: fake H.264 pictures, each version at its bitrate and its pace,
//!   only while the server says that someone receives it (F468); a keyframe
//!   at the start and at each server request, three times bigger. The sound
//!   of a share is fake Opus at 128 kbit/s.
//! - Received: every view is judged against what was asked (`views`), and
//!   everything that reaches the socket is counted.

mod config;
mod link;
mod outgoing;
mod session;
mod views;

use std::net::IpAddr;
use std::time::{Duration, Instant};

use anyhow::Context;
use disvoice_protocol::{
    ClientMessage, OfferSession, SessionDescription, UserId, VideoKind, VideoSlot, VideoVersion,
    VideoView,
};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

pub(crate) use outgoing::{Source, Track};
use session::Session;
pub(crate) use views::ViewReport;

/// What a client does in its `screen` session.
#[derive(Debug, Clone)]
pub(crate) struct ScreenPlan {
    /// Who it is.
    pub(crate) user: UserId,
    /// Videos it can send.
    pub(crate) sources: Vec<Source>,
    /// Slots it receives on, the sound of the shares included.
    pub(crate) slots: Vec<VideoSlot>,
    /// Rate of its downstream link, in kbit/s, if it is a slow one.
    pub(crate) slow_kbps: Option<u32>,
}

/// Result of a session.
#[derive(Debug, Clone, Default)]
pub(crate) struct ScreenReport {
    /// What it sent.
    pub(crate) sent: SentReport,
    /// Each of its views.
    pub(crate) views: Vec<ViewReport>,
    /// Sounds of the shares received.
    pub(crate) sounds: u64,
    /// Bytes received since the first picture, IP and UDP headers and
    /// packets sent again included.
    pub(crate) received_bytes: u64,
    /// Time since the first picture.
    pub(crate) receiving: Duration,
}

/// What a session sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SentReport {
    /// Pictures.
    pub(crate) frames: u64,
    /// Keyframes among them.
    pub(crate) keyframes: u64,
    /// Keyframe requests received from the server.
    pub(crate) keyframe_requests: u64,
    /// Bytes of the pictures.
    pub(crate) bytes: u64,
}

/// Order to a session.
enum Order {
    /// Server answer to the offer.
    Answer(String),
    /// Versions of this video that someone receives.
    Want(VideoKind, Vec<VideoVersion>),
    /// Everything watched, asked for at this instant.
    Watch(Vec<VideoView>, Instant),
    /// Asks for a keyframe on every view.
    AskKeyframes,
}

/// Synthetic `screen` session, in its task.
pub(crate) struct ScreenLink {
    orders: mpsc::Sender<Order>,
    connected: watch::Receiver<bool>,
    task: JoinHandle<ScreenReport>,
}

impl ScreenLink {
    /// Prepares the session on `local_ip` (local address towards the
    /// server); returns the `sdp_offer` offer to send.
    pub(crate) async fn start(
        local_ip: IpAddr,
        plan: ScreenPlan,
    ) -> anyhow::Result<(Self, ClientMessage)> {
        let (connected_tx, connected) = watch::channel(false);
        let (session, (sdp, tracks)) = Session::new(local_ip, plan, connected_tx).await?;
        let (orders, inbox) = mpsc::channel(16);
        let task = tokio::spawn(session.run(inbox));
        let offer = ClientMessage::SdpOffer {
            session: OfferSession::Screen { tracks },
            sdp: SessionDescription::new(sdp).context("« screen » offer too long")?,
        };
        let link = Self {
            orders,
            connected,
            task,
        };
        Ok((link, offer))
    }

    /// Server answer to the offer.
    pub(crate) async fn answer(&self, sdp: &SessionDescription) -> anyhow::Result<()> {
        self.order(Order::Answer(sdp.as_str().to_owned())).await
    }

    /// The server says which versions of this video someone receives.
    pub(crate) async fn want(
        &self,
        kind: VideoKind,
        versions: &[VideoVersion],
    ) -> anyhow::Result<()> {
        self.order(Order::Want(kind, versions.to_vec())).await
    }

    /// `set_video_views` is sent with these views at `now`.
    pub(crate) async fn watch(&self, views: &[VideoView], now: Instant) -> anyhow::Result<()> {
        self.order(Order::Watch(views.to_vec(), now)).await
    }

    /// Asks for a keyframe on every view, right away.
    pub(crate) async fn ask_keyframes(&self) -> anyhow::Result<()> {
        self.order(Order::AskKeyframes).await
    }

    async fn order(&self, order: Order) -> anyhow::Result<()> {
        let sent = self.orders.send(order).await;
        sent.ok().context("« screen » session closed")
    }

    /// Is the session established (ICE and DTLS)?
    pub(crate) fn is_connected(&self) -> bool {
        *self.connected.borrow()
    }

    /// Closes the session; returns its result.
    pub(crate) async fn finish(self) -> anyhow::Result<ScreenReport> {
        drop(self.orders);
        self.task.await.context("« screen » session interrupted")
    }
}
