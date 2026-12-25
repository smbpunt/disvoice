//! What the router and the shards tell each other.

use std::net::IpAddr;
use std::sync::Arc;

use disvoice_protocol::{
    ErrorCode, IceCandidateLine, OfferedTracks, SessionDescription, TrackRole, UserId, VideoSlot,
};
use str0m::media::MediaData;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};

use super::AnswerReply;
use super::inspect::Contents;
use super::peer::SessionId;
use super::relay::Target;
use super::stream::{Content, Stream};
use crate::voice::demux::Datagram;
use crate::voice::presence::Participant;

/// Order of the router, handled in order.
pub(super) enum Order {
    /// Offer of a session allowed to open.
    Offer {
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        tracks: OfferedTracks,
        reply: AnswerReply,
    },
    /// ICE candidate of a session.
    Candidate {
        who: Participant,
        candidate: IceCandidateLine,
        reply: oneshot::Sender<Result<(), ErrorCode>>,
    },
    /// Closes the session of this user, if there is one.
    Close(UserId),
    /// Requests a key frame of this stream from its sender.
    RequestKeyframe(Stream),
    /// Bitrate to look for on the link of this viewer, in kbit/s (F487).
    Desire(UserId, u32),
}

/// A frame to relay to viewers of this shard.
#[derive(Debug)]
pub(super) struct Delivery {
    pub(super) content: Content,
    pub(super) frame: Arc<MediaData>,
    /// Slots that receive it, in the session they were ready in.
    pub(super) targets: Vec<(SessionId, Target)>,
}

/// What a shard tells the router, in order for each user.
#[derive(Debug)]
pub(super) enum ShardEvent {
    /// The session of this user can carry these tracks, and no other; none:
    /// it is closed.
    Tracks {
        user: UserId,
        session: SessionId,
        roles: Vec<TrackRole>,
    },
    /// Picture received, already inspected: the shards share out this work.
    Picture {
        stream: Stream,
        contents: Contents,
        frame: Arc<MediaData>,
        /// Its place in the queue, given back once it is read.
        place: OwnedSemaphorePermit,
    },
    /// Sound received from the share of this user.
    Sound {
        user: UserId,
        frame: Arc<MediaData>,
        /// Its place in the queue, given back once it is read.
        place: OwnedSemaphorePermit,
    },
    /// A picture of this stream was dropped: the router lags.
    PictureMissed(Stream),
    /// This viewer lost a picture on this slot.
    PictureLost { user: UserId, slot: VideoSlot },
    /// New estimate of the link of this viewer, in kbit/s (F487).
    Estimate { user: UserId, kbps: u32 },
}

/// Way to the router: lossless, except for the frames, whose number is
/// bounded.
#[derive(Clone)]
pub(super) struct RouterLink {
    pub(super) events: mpsc::UnboundedSender<ShardEvent>,
    pub(super) places: Arc<Semaphore>,
}

impl RouterLink {
    pub(super) fn tell(&self, event: ShardEvent) {
        // Router stopped: the server is stopping.
        let _ = self.events.send(event);
    }

    /// Hands a frame of `user`, or drops it if the router lags. A lost sound
    /// calls for nothing.
    pub(super) fn hand(&self, user: UserId, content: Content, frame: Arc<MediaData>) {
        let place = Arc::clone(&self.places).try_acquire_owned();
        let event = match (place, content) {
            (Ok(place), Content::Picture(kind, version)) => ShardEvent::Picture {
                stream: Stream::of(user, kind, version),
                contents: Contents::of(&frame.data),
                frame,
                place,
            },
            (Err(_), Content::Picture(kind, version)) => {
                ShardEvent::PictureMissed(Stream::of(user, kind, version))
            }
            (Ok(place), Content::Sound) => ShardEvent::Sound { user, frame, place },
            (Err(_), Content::Sound) => return,
        };
        self.tell(event);
    }
}

/// Queues read by a shard.
pub(super) struct Inboxes {
    pub(super) datagrams: mpsc::Receiver<Datagram>,
    pub(super) orders: mpsc::UnboundedReceiver<Order>,
    pub(super) deliveries: mpsc::Receiver<Delivery>,
}
