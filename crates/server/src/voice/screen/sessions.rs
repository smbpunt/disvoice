//! `screen` sessions and relay of their frames: input/output layer
//! around the rules of `relay` (who receives what, when to request a key
//! frame, bitrate cap). All methods are synchronous; the screen
//! task calls them.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, IceCandidateLine, MediaSession, OfferedTracks, SessionDescription, UserId,
    VideoBitrate,
};
use str0m::config::CryptoProvider;
use str0m::media::MediaData;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

use super::peer::{PeerEvent, ScreenPeer};
use super::relay::{Fanout, FrameInfo, may_open};
use super::{Setup, VoiceEvent};
use crate::voice::demux::{Datagram, RouteChange, RouteKey};
use crate::voice::link::Endpoint;
use crate::voice::presence::Participant;
use crate::voice::sdp::parse_screen_offer;

/// `screen` sessions and relayed shares.
pub(crate) struct Sessions {
    crypto: Arc<CryptoProvider>,
    endpoint: Endpoint,
    routes: mpsc::UnboundedSender<RouteChange>,
    /// Seats in voice, held by the voice task: user →
    /// WebSocket session that occupies it.
    seats: HashMap<UserId, u64>,
    peers: HashMap<UserId, ScreenPeer>,
    fanout: Fanout,
    /// Events of the sessions not yet handled, with their user.
    events: VecDeque<(UserId, PeerEvent)>,
    scratch: Vec<PeerEvent>,
    targets: Vec<UserId>,
    /// Closed sessions whose end (DTLS `close_notify`) remains to be sent.
    closing: Vec<ScreenPeer>,
}

impl Sessions {
    /// No session.
    pub(crate) fn new(setup: Setup) -> Self {
        Self {
            crypto: setup.crypto,
            endpoint: setup.endpoint,
            routes: setup.routes,
            seats: HashMap::new(),
            peers: HashMap::new(),
            fanout: Fanout::new(setup.cap),
            events: VecDeque::new(),
            scratch: Vec::new(),
            targets: Vec::new(),
            closing: Vec::new(),
        }
    }

    /// Applies a change decided by the voice task.
    pub(crate) fn on_voice(&mut self, socket: &UdpSocket, event: VoiceEvent, now: Instant) {
        match event {
            VoiceEvent::Seated(Participant { user, serial }) => {
                self.seats.insert(user, serial);
            }
            VoiceEvent::Left(user) => {
                self.seats.remove(&user);
                self.fanout.left(user);
                self.close(user);
            }
            VoiceEvent::ShareStarted(user, audio) => self.fanout.start(user, audio, now),
            VoiceEvent::ShareStopped(user) => self.fanout.stop(user),
            VoiceEvent::Watch { viewer, sharer } => {
                let ready = self
                    .peers
                    .get(&viewer)
                    .is_some_and(ScreenPeer::receives_video);
                self.fanout.watch(viewer, sharer, ready);
            }
            VoiceEvent::Unwatch(viewer) => self.fanout.unwatch(viewer),
        }
        self.process(socket, now);
    }

    /// Offer of the `screen` session of `who`: only the WebSocket session
    /// seated in voice, which shares or watches, can open it. `tracks`: the
    /// role of the lines of `sdp`. An offer refused for its content leaves an
    /// already open session untouched.
    pub(crate) fn offer(
        &mut self,
        Participant { user, serial }: Participant,
        local_ip: IpAddr,
        (sdp, tracks): (&SessionDescription, &OfferedTracks),
        now: Instant,
    ) -> Result<SessionDescription, ErrorCode> {
        may_open(
            self.seats.get(&user).copied(),
            serial,
            self.fanout.has_use(user),
        )?;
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
            let answer = peer.accept_offer(offer)?;
            if let Some(ufrag) = peer.link().renewed_ufrag() {
                self.route(RouteChange::Register(ufrag, screen_key(user)));
            }
            return Ok(answer);
        }
        let candidate = self.endpoint.candidate_for(local_ip);
        let (mut peer, answer) =
            ScreenPeer::open(&self.crypto, candidate, serial, (sdp.as_str(), offer), now)?;
        let ufrag = peer.link().ufrag().to_owned();
        self.route(RouteChange::Register(ufrag, screen_key(user)));
        self.peers.insert(user, peer);
        Ok(answer)
    }

    /// ICE candidate of the `screen` session of `who`.
    pub(crate) fn candidate(
        &mut self,
        Participant { user, serial }: Participant,
        line: &IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        match self.peers.get_mut(&user) {
            Some(peer) if peer.serial() == serial => peer.link().add_remote_candidate(line),
            _ => Err(ErrorCode::InvalidState),
        }
    }

    /// New bitrate cap of the shares (F125).
    pub(crate) fn set_cap(&mut self, cap: VideoBitrate, now: Instant) {
        self.fanout.set_cap(cap, now);
    }

    /// Datagram routed to the `screen` session of a user.
    pub(crate) fn receive(&mut self, socket: &UdpSocket, datagram: &Datagram) {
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
        self.poll(socket, datagram.user);
        self.process(socket, datagram.at);
    }

    /// Advances the time of the sessions whose deadline has arrived; closes
    /// dead sessions (ICE lost).
    pub(crate) fn tick(&mut self, socket: &UdpSocket, now: Instant) {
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
            self.poll(socket, user);
        }
        self.process(socket, now);
        let dead: Vec<UserId> = self
            .peers
            .iter()
            .filter(|(_, peer)| !peer.is_alive())
            .map(|(user, _)| *user)
            .collect();
        for user in dead {
            self.peers.remove(&user);
            self.route(RouteChange::Forget(screen_key(user)));
        }
    }

    /// Sends what the sessions modified by a command have to send
    /// (session ends included), and recomputes their deadlines.
    pub(crate) fn flush(&mut self, socket: &UdpSocket) {
        for mut peer in self.closing.drain(..) {
            peer.poll(socket, &mut self.scratch);
            self.scratch.clear();
        }
        let users: Vec<UserId> = self.peers.keys().copied().collect();
        for user in users {
            self.poll(socket, user);
        }
        self.process(socket, Instant::now());
    }

    /// Sends the key frame requests due to the sharers; abandons
    /// those that a sharer cannot receive (absent, lost
    /// or not established session), so that none stays due without effect.
    pub(crate) fn request_keyframes(&mut self, socket: &UdpSocket, now: Instant) {
        let mut due = std::mem::take(&mut self.targets);
        self.fanout.due_keyframe_requests(now, &mut due);
        for sharer in due.drain(..) {
            let sent = self
                .peers
                .get_mut(&sharer)
                .is_some_and(ScreenPeer::request_keyframe);
            if sent {
                self.fanout.keyframe_requested(sharer, now);
                self.poll(socket, sharer);
            } else {
                self.fanout.keyframe_undeliverable(sharer);
            }
        }
        self.targets = due;
        self.process(socket, now);
    }

    /// Next deadline: sessions and key frame requests held
    /// (the latter only after `now`).
    pub(crate) fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let sessions = self.peers.values().map(ScreenPeer::deadline).min();
        match (sessions, self.fanout.next_deadline(now)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    fn route(&self, change: RouteChange) {
        // Loop stopped: the server is stopping, nothing left to route.
        let _ = self.routes.send(change);
    }

    /// Closes the `screen` session of `user`; its end goes out at the next send.
    fn close(&mut self, user: UserId) {
        if let Some(mut peer) = self.peers.remove(&user) {
            peer.close();
            self.route(RouteChange::Forget(screen_key(user)));
            self.closing.push(peer);
        }
    }

    fn poll(&mut self, socket: &UdpSocket, user: UserId) {
        let Some(peer) = self.peers.get_mut(&user) else {
            return;
        };
        peer.poll(socket, &mut self.scratch);
        self.events
            .extend(self.scratch.drain(..).map(|event| (user, event)));
    }

    /// Handles the events of the sessions, including those that their
    /// handling causes (a viewer who also shares).
    fn process(&mut self, socket: &UdpSocket, now: Instant) {
        while let Some((user, event)) = self.events.pop_front() {
            match event {
                PeerEvent::VideoReady => self.fanout.viewer_ready(user),
                PeerEvent::SharerReady => self.fanout.sharer_ready(user),
                PeerEvent::KeyframeRequest => self.fanout.viewer_wants_keyframe(user),
                PeerEvent::Video(frame) => self.relay_video(socket, user, &frame, now),
                PeerEvent::Audio(frame) => self.relay_audio(socket, user, &frame, now),
            }
        }
    }

    /// Relays a frame of `sharer` to their ready viewers, under the
    /// bitrate cap.
    fn relay_video(&mut self, socket: &UdpSocket, sharer: UserId, frame: &MediaData, now: Instant) {
        let info = FrameInfo {
            bytes: frame.data.len(),
            keyframe: frame.is_keyframe(),
            contiguous: frame.contiguous,
        };
        let mut targets = std::mem::take(&mut self.targets);
        let peers = &self.peers;
        self.fanout.video_targets(
            sharer,
            info,
            now,
            |viewer| peers.get(&viewer).is_some_and(ScreenPeer::receives_video),
            &mut targets,
        );
        for viewer in targets.drain(..) {
            if let Some(peer) = self.peers.get_mut(&viewer) {
                peer.write_video(frame);
            }
            self.poll(socket, viewer);
        }
        self.targets = targets;
    }

    /// Relays the sound of `sharer` to the viewers who already have their frame.
    fn relay_audio(&mut self, socket: &UdpSocket, sharer: UserId, frame: &MediaData, now: Instant) {
        let mut targets = std::mem::take(&mut self.targets);
        let peers = &self.peers;
        self.fanout.audio_targets(
            sharer,
            frame.data.len(),
            now,
            |viewer| peers.get(&viewer).is_some_and(ScreenPeer::receives_audio),
            &mut targets,
        );
        for viewer in targets.drain(..) {
            if let Some(peer) = self.peers.get_mut(&viewer) {
                peer.write_audio(frame);
            }
            self.poll(socket, viewer);
        }
        self.targets = targets;
    }
}

/// Routing key of the `screen` session of `user`.
fn screen_key(user: UserId) -> RouteKey {
    RouteKey {
        user,
        session: MediaSession::Screen,
    }
}
