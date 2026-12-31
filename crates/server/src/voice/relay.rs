//! State of the voice relay: presence, WebRTC sessions and frame routing.
//! All methods are synchronous; the messages to send on the
//! WebSocket are accumulated in `notices`, which the task loop
//! then passes to the session registry. Seats and moderation in
//! `seats`, negotiation of the sessions in `sessions`, announced videos in
//! `videos`, who speaks in `speaking`, priority speakers in `priority`, the
//! music of the channels in `music`.

mod music;
mod notice;
mod priority;
mod rights;
mod seats;
mod sessions;
mod speaking;
mod videos;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{MediaSession, TrackSource, UserId};
use str0m::config::CryptoProvider;
use str0m::media::MediaData;
use tokio::sync::mpsc;

use super::demux::{Datagram, RouteChange, RouteKey};
use super::link::Endpoint;
use super::music::Music;
use super::mutes::Mutes;
use super::outbox::Outbox;
use super::peer::Peer;
use super::presence::Presence;
use super::screen::{ScreenHandle, VoiceEvent};
use super::shares::Shares;
use super::speakers::Speakers;
use super::versions::ToldVersions;
use super::views::Views;
use super::watchers::ToldWatchers;
use super::webcams::Webcams;
use crate::rights::RightsTable;
pub(crate) use notice::Notice;

/// Voice relay: a single owner, the voice task.
pub(crate) struct Relay {
    crypto: Arc<CryptoProvider>,
    /// Address of the UDP port announced to clients.
    endpoint: Endpoint,
    /// The last rights received; nobody has any before the first.
    rights: Arc<RightsTable>,
    presence: Presence,
    /// Users whose mic is muted by an admin (F108).
    mutes: Mutes,
    /// Announced shares (F118).
    shares: Shares,
    /// Webcams on (F470).
    webcams: Webcams,
    /// Videos watched by each viewer (F461).
    views: Views,
    /// Versions the senders were told to send (F468).
    told: ToldVersions,
    /// Viewers the sharers and the admins were told of (F460).
    told_watchers: ToldWatchers,
    /// Who speaks (F25).
    speaking: Speakers,
    /// Ongoing priority speakers (F441).
    priority: Speakers,
    /// What each channel plays (F544).
    music: Music,
    peers: HashMap<UserId, Peer>,
    /// Routing table of the receive loop.
    routes: mpsc::UnboundedSender<RouteChange>,
    /// Screen task, kept informed of the seats and videos.
    screen: ScreenHandle,
    /// Frames received and not yet relayed, with their speaker.
    queue: VecDeque<(UserId, MediaData)>,
    scratch: Vec<MediaData>,
    notices: Vec<Notice>,
    /// Closed sessions whose end (DTLS `close_notify`, RTCP BYE) remains
    /// to be sent: the client learns it right away, without waiting for the ICE
    /// loss.
    closing: Vec<Peer>,
}

impl Relay {
    /// Empty relay; `muted`: mutes kept in the database (F109);
    /// `webcams`: none, with their limit; `music`: nothing plays.
    pub(crate) fn new(
        crypto: Arc<CryptoProvider>,
        endpoint: Endpoint,
        muted: HashSet<UserId>,
        routes: mpsc::UnboundedSender<RouteChange>,
        screen: ScreenHandle,
        (webcams, music): (Webcams, Music),
    ) -> Self {
        Self {
            crypto,
            endpoint,
            rights: Arc::default(),
            presence: Presence::default(),
            mutes: Mutes::new(muted),
            shares: Shares::default(),
            webcams,
            views: Views::default(),
            told: ToldVersions::default(),
            told_watchers: ToldWatchers::default(),
            speaking: Speakers::default(),
            priority: Speakers::default(),
            music,
            peers: HashMap::new(),
            routes,
            screen,
            queue: VecDeque::new(),
            scratch: Vec::new(),
            notices: Vec::new(),
            closing: Vec::new(),
        }
    }

    /// Signaling messages produced since the last call.
    pub(crate) fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// Passes a routing change to the receive loop.
    pub(super) fn route(&self, change: RouteChange) {
        // Loop stopped: the server is stopping, nothing left to route.
        let _ = self.routes.send(change);
    }

    /// Keeps the screen task up to date on the seats and videos.
    pub(super) fn tell_screen(&self, event: VoiceEvent) {
        self.screen.notify(event);
    }

    /// Datagram routed to the voice session of a user: handed to
    /// their session, then the frames it releases are relayed to the other
    /// members of the channel.
    pub(crate) fn receive(&mut self, outbox: &mut Outbox, datagram: Datagram) {
        let user = datagram.user;
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        let verified = peer
            .link()
            .receive(datagram.at, datagram.source, &datagram.data);
        if verified {
            // STUN integrity verified: the address is routed to the session.
            self.route(RouteChange::Learn(datagram.source, voice_key(user)));
        }
        self.poll(outbox, user);
        self.relay_queued(outbox);
    }

    /// Advances the time of the sessions whose deadline has arrived.
    pub(crate) fn tick(&mut self, outbox: &mut Outbox, now: Instant) {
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
            self.poll(outbox, user);
        }
        self.relay_queued(outbox);
        self.drop_dead_sessions();
    }

    /// Sends what the sessions modified by the signaling have to
    /// send, and recomputes their deadlines.
    pub(crate) fn flush(&mut self, outbox: &mut Outbox) {
        // A closed session sends its end once, at best, then
        // disappears; its last frames are not relayed.
        for mut peer in self.closing.drain(..) {
            peer.poll(outbox, &mut self.scratch);
            self.scratch.clear();
        }
        let users: Vec<UserId> = self.peers.keys().copied().collect();
        for user in users {
            self.poll(outbox, user);
        }
        self.relay_queued(outbox);
    }

    /// Next deadline: sessions, versions to withdraw, and frames of music.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        let sessions = self.peers.values().map(Peer::deadline);
        let others = [self.told.next_deadline(), self.music.deadline()];
        sessions.chain(others.into_iter().flatten()).min()
    }

    fn poll(&mut self, outbox: &mut Outbox, user: UserId) {
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        peer.poll(outbox, &mut self.scratch);
        self.queue
            .extend(self.scratch.drain(..).map(|frame| (user, frame)));
    }

    /// Relays each received frame to the other members of the channel of its
    /// speaker, and only to them.
    fn relay_queued(&mut self, outbox: &mut Outbox) {
        let Self {
            presence,
            peers,
            queue,
            scratch,
            ..
        } = self;
        while let Some((source, frame)) = queue.pop_front() {
            for listener in presence.listeners_of(source) {
                if let Some(peer) = peers.get_mut(&listener) {
                    peer.relay(TrackSource::Member { user_id: source }, &frame);
                    peer.poll(outbox, scratch);
                    queue.extend(scratch.drain(..).map(|frame| (listener, frame)));
                }
            }
        }
    }

    /// A dead session (ICE lost) is closed; the user stays in
    /// the channel and can send an offer again, without their priority (F441).
    /// Nobody hears them any more: they no longer speak.
    fn drop_dead_sessions(&mut self) {
        let dead: Vec<UserId> = self
            .peers
            .iter()
            .filter(|(_, peer)| !peer.is_alive())
            .map(|(user, _)| *user)
            .collect();
        for user in dead {
            self.peers.remove(&user);
            self.route(RouteChange::Forget(voice_key(user)));
            self.end_priority(user);
            self.end_speaking(user);
        }
    }
}

/// Routing key of the voice session of `user`.
pub(super) fn voice_key(user: UserId) -> RouteKey {
    RouteKey {
        user,
        session: MediaSession::Voice,
    }
}
