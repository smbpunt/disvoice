//! WebRTC negotiation of the `voice` sessions: offers and answers in both
//! directions, ICE candidates, and the tracks announced to each listener.

use std::net::IpAddr;
use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, IceCandidateLine, MediaId, MediaSession, ServerMessage, SessionDescription,
    TrackSource, UserId,
};

use super::{Notice, Relay, voice_key};
use crate::voice::demux::RouteChange;
use crate::voice::peer::Peer;
use crate::voice::presence::Participant;

impl Relay {
    /// SDP offer of the client: opens its session, or renegotiates it.
    /// Only the session that joined the channel can negotiate: another
    /// session must first send `join_voice`.
    pub(crate) fn offer(
        &mut self,
        Participant { user, serial }: Participant,
        local_ip: IpAddr,
        sdp: &SessionDescription,
        now: Instant,
    ) -> Result<(), ErrorCode> {
        self.seat(user, serial)?;
        let answer = match self.peers.get_mut(&user) {
            Some(peer) => {
                let answer = peer.accept_offer(sdp.as_str())?;
                if let Some(ufrag) = peer.link().renewed_ufrag() {
                    self.route(RouteChange::Register(ufrag, voice_key(user)));
                }
                answer
            }
            None => self.open_peer(user, local_ip, sdp, now)?,
        };
        let answer = ServerMessage::SdpAnswer {
            session: MediaSession::Voice,
            sdp: answer,
        };
        self.notices.push(Notice::To(user, answer));
        self.renegotiate(user);
        Ok(())
    }

    fn open_peer(
        &mut self,
        user: UserId,
        local_ip: IpAddr,
        sdp: &SessionDescription,
        now: Instant,
    ) -> Result<SessionDescription, ErrorCode> {
        let candidate = self.endpoint.candidate_for(local_ip);
        let (mut peer, answer) = Peer::open(&self.crypto, candidate, sdp.as_str(), now)?;
        peer.set_muted(self.mutes.contains(user));
        for source in self.presence.listeners_of(user) {
            peer.tracks_mut().open(source);
        }
        let ufrag = peer.link().ufrag().to_owned();
        self.route(RouteChange::Register(ufrag, voice_key(user)));
        self.peers.insert(user, peer);
        Ok(answer)
    }

    /// Response of the client to a server offer.
    /// Even refused, the response restarts the negotiation of the pending
    /// tracks, so that none stays blocked.
    pub(crate) fn answer(
        &mut self,
        Participant { user, serial }: Participant,
        sdp: &SessionDescription,
    ) -> Result<(), ErrorCode> {
        let result = self.peer_of(user, serial)?.accept_answer(sdp.as_str());
        self.renegotiate(user);
        result
    }

    /// ICE candidate of the client.
    pub(crate) fn candidate(
        &mut self,
        Participant { user, serial }: Participant,
        line: &IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        self.peer_of(user, serial)?.add_remote_candidate(line)
    }

    /// The client read the `voice_track` of these tracks: the voices they
    /// carry can go out. Tracks of a session closed since are ignored.
    pub(crate) fn tracks_read(
        &mut self,
        Participant { user, serial }: Participant,
        mids: &[MediaId],
    ) {
        if let Ok(peer) = self.peer_of(user, serial) {
            for mid in mids {
                peer.tracks_mut().read(mid.as_str().into());
            }
        }
    }

    /// Session of a voice member; `invalid_state` outside voice or
    /// before the initial offer.
    fn peer_of(&mut self, user: UserId, serial: u64) -> Result<&mut Peer, ErrorCode> {
        self.seat(user, serial)?;
        self.peers.get_mut(&user).ok_or(ErrorCode::InvalidState)
    }

    /// Tells the client who its tracks carry since the last change of the
    /// channel, and offers it the missing ones: a `voice_track` per track
    /// given, then the offer if there is one.
    pub(super) fn renegotiate(&mut self, user: UserId) {
        let Some(renegotiation) = self.peers.get_mut(&user).map(Peer::renegotiate) else {
            return;
        };
        for (source, mid) in renegotiation.given {
            let track = ServerMessage::VoiceTrack {
                source: TrackSource::Member { user_id: source },
                mid,
            };
            self.notices.push(Notice::To(user, track));
        }
        if let Some(sdp) = renegotiation.offer {
            let offer = ServerMessage::SdpOffer {
                session: MediaSession::Voice,
                sdp,
            };
            self.notices.push(Notice::To(user, offer));
        }
    }
}
