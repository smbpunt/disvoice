//! Screen shard: the `screen` sessions of part of the users, in a task of
//! its own. It encrypts, sends and receives; who receives what is decided by
//! the router, to which it hands every frame and every event. Its work grows
//! with the number of viewers: that is what is shared out.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, IceCandidateLine, MediaSession, OfferedTracks, SessionDescription, TrackRole,
    UserId, VideoSlot,
};
use str0m::media::{MediaData, Mid};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};

use super::inspect::Contents;
use super::peer::{PeerEvent, ScreenPeer, SessionId};
use super::relay::Target;
use super::stream::{Content, Stream};
use super::{AnswerReply, IDLE_WAKEUP, Setup, relay::may_open};
use crate::voice::DATAGRAM_BATCH;
use crate::voice::demux::{Datagram, RouteChange, RouteKey};
use crate::voice::outbox::Outbox;
use crate::voice::presence::Participant;
use crate::voice::sdp::parse_screen_offer;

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
}

/// Way to the router: lossless, except for the frames, whose number is
/// bounded.
#[derive(Clone)]
pub(super) struct RouterLink {
    pub(super) events: mpsc::UnboundedSender<ShardEvent>,
    pub(super) places: Arc<Semaphore>,
}

impl RouterLink {
    fn tell(&self, event: ShardEvent) {
        // Router stopped: the server is stopping.
        let _ = self.events.send(event);
    }

    /// Hands a frame of `user`, or drops it if the router lags. A lost sound
    /// calls for nothing.
    fn hand(&self, user: UserId, content: Content, frame: Arc<MediaData>) {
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

/// Runs the shard until the end of the receive loop.
pub(super) async fn run(mut shard: Shard, mut inboxes: Inboxes) {
    loop {
        let deadline = shard.next_deadline();
        tokio::select! {
            datagram = inboxes.datagrams.recv() => {
                let Some(datagram) = datagram else { break };
                shard.receive(&datagram);
                for _ in 0..DATAGRAM_BATCH {
                    let Ok(datagram) = inboxes.datagrams.try_recv() else { break };
                    shard.receive(&datagram);
                }
            }
            order = inboxes.orders.recv() => {
                let Some(order) = order else { break };
                shard.execute(order);
            }
            delivery = inboxes.deliveries.recv() => {
                let Some(delivery) = delivery else { break };
                shard.deliver(&delivery);
            }
            () = shard.outbox.writable(), if !shard.outbox.is_empty() => {
                shard.outbox.drain(Instant::now());
            }
            () = tokio::time::sleep_until(deadline.into()) => shard.tick(Instant::now()),
        }
    }
}

/// `screen` sessions of the users of a shard.
pub(super) struct Shard {
    setup: Setup,
    router: RouterLink,
    outbox: Outbox,
    peers: HashMap<UserId, ScreenPeer>,
    /// Sessions opened so far.
    opened: u64,
    scratch: Vec<PeerEvent>,
}

impl Shard {
    /// No session.
    pub(super) fn new(setup: Setup, router: RouterLink) -> Self {
        Self {
            outbox: Outbox::new(Arc::clone(&setup.socket)),
            setup,
            router,
            peers: HashMap::new(),
            opened: 0,
            scratch: Vec::new(),
        }
    }

    fn execute(&mut self, order: Order) {
        match order {
            Order::Offer {
                who,
                local_ip,
                sdp,
                tracks,
                reply,
            } => {
                let before = self.peers.get(&who.user).map(ScreenPeer::usable_tracks);
                let answer = self.offer(who, local_ip, &sdp, &tracks);
                let accepted = answer.is_ok();
                let _ = reply.send(answer);
                if accepted {
                    self.tell_tracks(who.user, &before.unwrap_or_default());
                    self.poll(who.user);
                }
            }
            Order::Candidate {
                who,
                candidate,
                reply,
            } => {
                let _ = reply.send(self.candidate(who, &candidate));
                self.poll(who.user);
            }
            Order::Close(user) => self.close(user),
            Order::RequestKeyframe(stream) => {
                let sender = stream.video.user;
                if let Some(peer) = self.peers.get_mut(&sender) {
                    peer.request_keyframe(stream.role());
                }
                self.poll(sender);
            }
        }
    }

    /// Offer of the `screen` session of `who`, that the router allowed. An
    /// offer refused for its content leaves an already open session
    /// untouched.
    fn offer(
        &mut self,
        Participant { user, serial }: Participant,
        local_ip: IpAddr,
        sdp: &SessionDescription,
        tracks: &OfferedTracks,
    ) -> Result<SessionDescription, ErrorCode> {
        let offer = parse_screen_offer(sdp.as_str(), tracks)?;
        if self
            .peers
            .get(&user)
            .is_some_and(|peer| peer.is_from_another_session(sdp.as_str()))
        {
            self.close(user);
        }
        if let Some(peer) = self.peers.get_mut(&user) {
            may_open(Some(peer.serial()), serial, true)?;
            let answer = peer.accept_offer(offer, tracks)?;
            if let Some(ufrag) = peer.link().renewed_ufrag() {
                self.route(RouteChange::Register(ufrag, screen_key(user)));
            }
            return Ok(answer);
        }
        self.opened += 1;
        let ids = (SessionId(self.opened), serial);
        let candidate = self.setup.endpoint.candidate_for(local_ip);
        let now = Instant::now();
        let mut peer = ScreenPeer::open(&self.setup.crypto, candidate, ids, sdp.as_str(), now)?;
        let answer = peer.accept_offer(offer, tracks)?;
        let ufrag = peer.link().ufrag().to_owned();
        self.route(RouteChange::Register(ufrag, screen_key(user)));
        self.peers.insert(user, peer);
        Ok(answer)
    }

    fn candidate(
        &mut self,
        Participant { user, serial }: Participant,
        line: &IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        match self.peers.get_mut(&user) {
            Some(peer) if peer.serial() == serial => peer.link().add_remote_candidate(line),
            _ => Err(ErrorCode::InvalidState),
        }
    }

    /// Relays a frame to its targets; those whose session closed since are
    /// left out.
    fn deliver(&mut self, delivery: &Delivery) {
        for (session, target) in &delivery.targets {
            let Some(peer) = self
                .peers
                .get_mut(&target.viewer)
                .filter(|peer| peer.id() == *session)
            else {
                continue;
            };
            peer.write(delivery.content, *target, &delivery.frame);
            self.poll(target.viewer);
        }
    }

    /// Datagram routed to the `screen` session of a user of this shard.
    fn receive(&mut self, datagram: &Datagram) {
        let Some(peer) = self.peers.get_mut(&datagram.user) else {
            return;
        };
        let verified = peer
            .link()
            .receive(datagram.at, datagram.source, &datagram.data);
        if verified {
            let key = screen_key(datagram.user);
            self.route(RouteChange::Learn(datagram.source, key));
        }
        self.poll(datagram.user);
    }

    /// Advances the time of the sessions whose deadline has arrived.
    fn tick(&mut self, now: Instant) {
        let due: Vec<UserId> = self
            .peers
            .iter()
            .filter(|(_, peer)| peer.deadline() <= now)
            .map(|(user, _)| *user)
            .collect();
        for user in due {
            if let Some(peer) = self.peers.get_mut(&user) {
                peer.link().timeout(now);
            }
            self.poll(user);
        }
    }

    fn next_deadline(&self) -> Instant {
        let sessions = self.peers.values().map(ScreenPeer::deadline).min();
        sessions.unwrap_or_else(|| Instant::now() + IDLE_WAKEUP)
    }

    fn route(&self, change: RouteChange) {
        // Loop stopped: the server is stopping, nothing left to route.
        let _ = self.setup.routes.send(change);
    }

    /// Tells the router what the session of `user` can carry. A role that
    /// changed line since `before` starts from nothing: it is taken away
    /// first.
    fn tell_tracks(&self, user: UserId, before: &[(Mid, TrackRole)]) {
        let Some(peer) = self.peers.get(&user) else {
            return;
        };
        let tracks = peer.usable_tracks();
        let tell = |tracks: &[(Mid, TrackRole)]| {
            self.router.tell(ShardEvent::Tracks {
                user,
                session: peer.id(),
                roles: tracks.iter().map(|(_, role)| *role).collect(),
            });
        };
        let mut kept = tracks.clone();
        kept.retain(|track| before.contains(track));
        if kept.len() < before.len() {
            tell(&kept);
        }
        tell(&tracks);
    }

    /// Closes the session of `user`, if there is one: its end (DTLS
    /// `close_notify`) goes out, and its last frames are not relayed.
    fn close(&mut self, user: UserId) {
        let Some(mut peer) = self.peers.remove(&user) else {
            return;
        };
        self.route(RouteChange::Forget(screen_key(user)));
        self.router.tell(ShardEvent::Tracks {
            user,
            session: peer.id(),
            roles: Vec::new(),
        });
        peer.close();
        peer.poll(&mut self.outbox, &mut self.scratch);
        self.scratch.clear();
    }

    /// Sends what the session of `user` has to send, and hands its events to
    /// the router. A session that ended (closed by its client, ICE lost) is
    /// closed at once: nothing more is to be relayed to it.
    fn poll(&mut self, user: UserId) {
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        let mut events = std::mem::take(&mut self.scratch);
        peer.poll(&mut self.outbox, &mut events);
        for event in events.drain(..) {
            match event {
                PeerEvent::Connected => self.tell_tracks(user, &[]),
                PeerEvent::Media(content, frame) => self.router.hand(user, content, frame),
                PeerEvent::PictureLost(slot) => {
                    self.router.tell(ShardEvent::PictureLost { user, slot });
                }
            }
        }
        self.scratch = events;
        if self.peers.get(&user).is_some_and(|peer| !peer.is_alive()) {
            self.close(user);
        }
    }
}

/// Routing key of the `screen` session of `user`.
fn screen_key(user: UserId) -> RouteKey {
    RouteKey {
        user,
        session: MediaSession::Screen,
    }
}
