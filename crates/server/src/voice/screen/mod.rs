//! Relay of the shares and webcams (F117, F120, F124, F125, F461, F468, F470
//! to F474), in its own Tokio
//! runtime: video never goes through the voice task nor holds a thread that
//! the voice waits for.
//!
//! - The router (`router`) owns the rules (`relay`): who receives which
//!   frame, when a key frame is requested, what the limits let through.
//! - `fit` chooses what a viewer on too slow a link receives in less (F487);
//!   the viewers and the senders learn it through the voice task.
//! - The shards (`shard`) own the `screen` sessions, each those of part of
//!   the users, and receive their datagrams from the receive loop: they
//!   carry the cost of the encryption, which grows with the viewers.
//!
//! The voice task, which holds the seats, the announced videos and the
//! views, signals each change (`VoiceEvent`); the WebSocket sessions pass the
//! SDP offer and the candidates of their `screen` session. Both arrive at the
//! router in the same queue, in order: an accepted `set_video_views` always
//! precedes the offer that follows it.

mod budget;
mod downlink;
mod estimate;
mod fit;
mod inspect;
mod keyframe;
mod limits;
mod mark;
mod messages;
mod peer;
mod relay;
mod router;
mod shard;
mod stream;
mod weight;

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ErrorCode, IceCandidateLine, OfferedTracks, SessionDescription, ShareAudio, UserId,
    VideoLimits, VideoView,
};
use str0m::config::CryptoProvider;
use tokio::net::UdpSocket;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio::task::JoinHandle;

use super::DATAGRAM_QUEUE;
use super::demux::{Datagram, RouteChange};
use super::link::Endpoint;
use super::presence::Participant;
use super::views::{VideoId, ViewsLowered};
use messages::{Inboxes, RouterLink};
use router::{Router, ShardLink};
use shard::Shard;

/// Maximum wait without a deadline.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Frames waiting for a shard: about half a second of all the videos of a
/// full channel.
const DELIVERY_QUEUE: usize = 512;

/// Frames waiting for the router, all shards together: beyond, they are
/// dropped, the server does not fill its memory with late pictures.
const ROUTER_FRAMES: usize = 512;

/// Change signaled by the voice task, which decides it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VoiceEvent {
    /// This WebSocket session occupies a seat in this voice channel, as its
    /// guest or not (F110).
    Seated {
        /// The session.
        who: Participant,
        /// The channel.
        channel: ChannelId,
        /// Moved there without seeing it.
        guest: bool,
    },
    /// This user left voice (departure, move, removal,
    /// disconnection): their `screen` session closes.
    Left(UserId),
    /// This user shares, with or without sound.
    ShareStarted(UserId, ShareAudio),
    /// Their share now has this sound (F456).
    ShareUpdated(UserId, ShareAudio),
    /// This user turned their webcam on (F470).
    WebcamStarted(UserId),
    /// This video stopped.
    VideoStopped(VideoId),
    /// This viewer watches these videos, all on in their channel, and
    /// nothing else.
    Views(UserId, Vec<VideoView>),
}

/// Response to an offer: the SDP answer.
type AnswerReply = oneshot::Sender<Result<SessionDescription, ErrorCode>>;

enum Command {
    Voice(VoiceEvent),
    Offer {
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        tracks: OfferedTracks,
        reply: AnswerReply,
    },
    Candidate {
        who: Participant,
        candidate: IceCandidateLine,
        reply: oneshot::Sender<Result<(), ErrorCode>>,
    },
    Limits(VideoLimits),
}

/// Access to the screen tasks.
///
/// Unbounded queue: the voice task must never wait for the screen, and
/// each WebSocket session has only one request in progress at a time (bounded
/// by its pace): the queue grows only with the number of sessions.
#[derive(Clone)]
pub(crate) struct ScreenHandle {
    commands: mpsc::UnboundedSender<Command>,
}

impl ScreenHandle {
    /// Signals a change of seats or videos, without waiting.
    pub(crate) fn notify(&self, event: VoiceEvent) {
        // Task stopped: the server is stopping.
        let _ = self.commands.send(Command::Voice(event));
    }

    /// SDP offer of the `screen` session of `who`; returns the answer.
    pub(crate) async fn offer(
        &self,
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        tracks: OfferedTracks,
    ) -> Result<SessionDescription, ErrorCode> {
        let (reply, response) = oneshot::channel();
        let command = Command::Offer {
            who,
            local_ip,
            sdp,
            tracks,
            reply,
        };
        self.commands.send(command).map_err(closed)?;
        response.await.map_err(closed)?
    }

    /// ICE candidate of the `screen` session of `who`.
    pub(crate) async fn candidate(
        &self,
        who: Participant,
        candidate: IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        let (reply, response) = oneshot::channel();
        let command = Command::Candidate {
            who,
            candidate,
            reply,
        };
        self.commands.send(command).map_err(closed)?;
        response.await.map_err(closed)?
    }

    /// New limits of the videos (F125, F472, F474).
    pub(crate) fn set_limits(&self, limits: VideoLimits) {
        let _ = self.commands.send(Command::Limits(limits));
    }
}

/// The screen tasks stopped.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("screen tasks stopped")]
struct ScreenClosed;

fn closed<E>(_: E) -> ErrorCode {
    crate::net::internal(ScreenClosed)
}

/// What the tasks share with the rest of voice.
#[derive(Clone)]
pub(crate) struct Setup {
    /// UDP port, for sending.
    pub(crate) socket: Arc<UdpSocket>,
    /// Cryptographic provider of DTLS-SRTP.
    pub(crate) crypto: Arc<CryptoProvider>,
    /// Address of the UDP port announced to clients.
    pub(crate) endpoint: Endpoint,
    /// Limits of the videos at startup.
    pub(crate) limits: VideoLimits,
    /// Routing table of the receive loop.
    pub(crate) routes: mpsc::UnboundedSender<RouteChange>,
    /// Viewers served less than they ask (F487), towards the voice task.
    pub(crate) lowered: mpsc::UnboundedSender<ViewsLowered>,
}

/// Datagram queues of the shards.
pub(crate) struct ScreenInboxes(Vec<mpsc::Sender<Datagram>>);

impl ScreenInboxes {
    /// Queue of the shard that owns the session of `user`.
    pub(crate) fn of(&self, user: UserId) -> &mpsc::Sender<Datagram> {
        &self.0[shard_of(user, self.0.len())]
    }
}

/// Shard of `user` among `count`.
fn shard_of(user: UserId, count: usize) -> usize {
    // Less than `count`: fits in a `usize`.
    (user.get() % count as u64) as usize
}

/// Shards of the server: one core each, without taking them all.
fn shard_count() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    cores.clamp(2, 4)
}

/// Screen tasks started, and their runtime.
pub(crate) struct ScreenTasks {
    tasks: Vec<JoinHandle<()>>,
    runtime: Option<Runtime>,
}

impl ScreenTasks {
    /// Waits for the end of the tasks, which follows that of the receive
    /// loop.
    pub(crate) async fn stopped(mut self) {
        for task in std::mem::take(&mut self.tasks) {
            if let Err(error) = task.await {
                tracing::warn!("screen task stopped: {error}");
            }
        }
    }
}

/// A runtime cannot be dropped as is from a task: it would wait for its
/// threads.
impl Drop for ScreenTasks {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

/// Starts the tasks; they stop with the receive loop (end of the datagram
/// queues).
pub(crate) fn spawn(setup: Setup) -> std::io::Result<(ScreenHandle, ScreenInboxes, ScreenTasks)> {
    let count = shard_count();
    // One thread more for the router, which the shards never delay.
    let runtime = Builder::new_multi_thread()
        .worker_threads(count + 1)
        .thread_name("screen")
        .enable_time()
        .build()?;
    let (events, event_inbox) = mpsc::unbounded_channel();
    let events = RouterLink {
        events,
        places: Arc::new(Semaphore::new(ROUTER_FRAMES)),
    };
    let (mut links, mut inboxes, mut tasks) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..count {
        let (datagrams, datagram_inbox) = mpsc::channel(DATAGRAM_QUEUE);
        let (orders, order_inbox) = mpsc::unbounded_channel();
        let (deliveries, delivery_inbox) = mpsc::channel(DELIVERY_QUEUE);
        links.push(ShardLink { orders, deliveries });
        inboxes.push(datagrams);
        let shard = Shard::new(setup.clone(), events.clone());
        let inbox = Inboxes {
            datagrams: datagram_inbox,
            orders: order_inbox,
            deliveries: delivery_inbox,
        };
        tasks.push(runtime.spawn(shard::run(shard, inbox)));
    }
    let (commands, command_inbox) = mpsc::unbounded_channel();
    let router = Router::new(setup.limits, links, setup.lowered);
    tasks.push(runtime.spawn(router::run(router, command_inbox, event_inbox)));
    let tasks = ScreenTasks {
        tasks,
        runtime: Some(runtime),
    };
    Ok((ScreenHandle { commands }, ScreenInboxes(inboxes), tasks))
}
