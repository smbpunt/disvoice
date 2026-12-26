//! State of the voice relay: presence, WebRTC sessions and frame routing.
//! All methods are synchronous; the messages to send on the
//! WebSocket are accumulated in `notices`, which the task loop
//! then passes to the session registry. WebRTC negotiation in
//! `negotiation`, seats and moderation in `seats`, announced videos in `videos`, priority speakers in `priority`.

mod negotiation;
mod priority;
mod seats;
mod videos;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{ChannelId, ErrorCode, MediaSession, ServerMessage, SpeakingState, UserId};
use str0m::config::CryptoProvider;
use str0m::media::MediaData;
use tokio::sync::mpsc;

use super::demux::{Datagram, RouteChange, RouteKey};
use super::link::Endpoint;
use super::mutes::Mutes;
use super::outbox::Outbox;
use super::peer::Peer;
use super::presence::{Participant, Presence};
use super::priority::PrioritySpeakers;
use super::screen::{ScreenHandle, VoiceEvent};
use super::shares::Shares;
use super::versions::ToldVersions;
use super::views::Views;
use super::watchers::ToldWatchers;
use super::webcams::Webcams;

/// Signaling message to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Notice {
    /// To the connected users who see this channel (F12, F25, F74).
    Channel(ChannelId, ServerMessage),
    /// Departure from voice of this user: to the connected users who see this
    /// channel, and to them once even if they no longer see it (F136).
    Departure(ChannelId, UserId, ServerMessage),
    /// To this user, present in this voice channel (F440).
    Present(ChannelId, UserId, ServerMessage),
    /// Who watches a share (F460): to its sharer and to the admins who see the
    /// channel, or to `reader` alone if they are among them.
    Watchers {
        channel: ChannelId,
        sharer: UserId,
        reader: Option<UserId>,
        message: ServerMessage,
    },
    /// To a single user.
    To(UserId, ServerMessage),
    /// To all connected users.
    Everyone(ServerMessage),
    /// This user was just moved into a reserved channel, where they
    /// are invited (F110): before the messages of this channel.
    GuestEntered(UserId, ChannelId),
    /// This user left the reserved channel where they were invited (F110).
    GuestLeft(UserId, ChannelId),
    /// This user is now seated in voice (`true`, before their
    /// `voice_joined`) or no longer (`false`, after their `voice_left`): an
    /// invisible user is seen by the others only there (F286).
    InVoice(UserId, bool),
    /// Seat taken or left, for the playback task: it comes after the messages
    /// that tell the registry what this user sees from there (F110), for its
    /// own to be filtered accordingly.
    Seat(VoiceEvent),
}

/// Voice relay: a single owner, the voice task.
pub(crate) struct Relay {
    crypto: Arc<CryptoProvider>,
    /// Address of the UDP port announced to clients.
    endpoint: Endpoint,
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
    /// Ongoing priority speakers (F441).
    priority: PrioritySpeakers,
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
    /// `webcams`: none, with their limit.
    pub(crate) fn new(
        crypto: Arc<CryptoProvider>,
        endpoint: Endpoint,
        muted: HashSet<UserId>,
        routes: mpsc::UnboundedSender<RouteChange>,
        screen: ScreenHandle,
        webcams: Webcams,
    ) -> Self {
        Self {
            crypto,
            endpoint,
            presence: Presence::default(),
            mutes: Mutes::new(muted),
            shares: Shares::default(),
            webcams,
            views: Views::default(),
            told: ToldVersions::default(),
            told_watchers: ToldWatchers::default(),
            priority: PrioritySpeakers::default(),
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

    /// Start or end of speech (F25), broadcast to those who see the channel.
    /// A user muted by an admin does not speak (F108).
    pub(crate) fn speaking(
        &mut self,
        Participant { user, serial }: Participant,
        state: SpeakingState,
    ) -> Result<(), ErrorCode> {
        let channel = self.seat(user, serial)?;
        if self.mutes.contains(user) {
            return Err(ErrorCode::InvalidState);
        }
        let changed = ServerMessage::SpeakingChanged {
            user_id: user,
            channel_id: channel,
            state,
        };
        self.notices.push(Notice::Channel(channel, changed));
        Ok(())
    }

    /// Channel of session `serial` of `user`; `invalid_state` outside
    /// voice or from another session.
    fn seat(&self, user: UserId, serial: u64) -> Result<ChannelId, ErrorCode> {
        self.presence
            .channel_of_session(user, serial)
            .ok_or(ErrorCode::InvalidState)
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

    /// Next deadline: sessions, and versions to withdraw.
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        let sessions = self.peers.values().map(Peer::deadline);
        sessions.chain(self.told.next_deadline()).min()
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
                    peer.relay(source, &frame);
                    peer.poll(outbox, scratch);
                    queue.extend(scratch.drain(..).map(|frame| (listener, frame)));
                }
            }
        }
    }

    /// A dead session (ICE lost) is closed; the user stays in
    /// the channel and can send an offer again, without their priority (F441).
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
