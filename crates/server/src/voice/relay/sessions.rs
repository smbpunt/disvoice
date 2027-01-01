//! Negotiation of the `voice` WebRTC sessions: the offers and answers of the
//! clients, and the offers of the server when the tracks of a channel change.

use std::net::IpAddr;
use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ErrorCode, IceCandidateLine, MediaSession, ServerMessage, SessionDescription,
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
        self.renegotiate(user, now);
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
        let seat = self.presence.seat_of(user).ok_or(ErrorCode::InvalidState)?;
        let (mut peer, answer) = Peer::open(&self.crypto, candidate, sdp.as_str(), now)?;
        peer.set_muted(self.mutes.contains(user));
        peer.set_speech(seat.speech);
        for source in self.presence.listeners_of(user) {
            peer.tracks_mut()
                .open(TrackSource::Member { user_id: source });
        }
        // Whoever arrives in the middle of a piece hears it at once (F544).
        if self.music.plays_in(seat.channel) {
            peer.tracks_mut().open(TrackSource::Music);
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
        now: Instant,
    ) -> Result<(), ErrorCode> {
        let result = self.peer_of(user, serial)?.accept_answer(sdp.as_str());
        self.renegotiate(user, now);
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

    /// Session of a voice member; `invalid_state` outside voice or
    /// before the initial offer.
    fn peer_of(&mut self, user: UserId, serial: u64) -> Result<&mut Peer, ErrorCode> {
        self.seat(user, serial)?;
        self.peers.get_mut(&user).ok_or(ErrorCode::InvalidState)
    }

    /// Channel of session `serial` of `user`; `invalid_state` outside
    /// voice or from another session.
    pub(super) fn seat(&self, user: UserId, serial: u64) -> Result<ChannelId, ErrorCode> {
        self.presence
            .channel_of_session(user, serial)
            .ok_or(ErrorCode::InvalidState)
    }

    /// Sends the client an offer for the tracks to open or close,
    /// preceded by a `voice_track` per opened track.
    pub(super) fn renegotiate(&mut self, user: UserId, now: Instant) {
        let peer = self.peers.get_mut(&user);
        let Some(renegotiation) = peer.and_then(|peer| peer.renegotiate(now)) else {
            return;
        };
        for (source, mid) in renegotiation.opened {
            let track = ServerMessage::VoiceTrack { source, mid };
            self.notices.push(Notice::To(user, track));
        }
        let offer = ServerMessage::SdpOffer {
            session: MediaSession::Voice,
            sdp: renegotiation.sdp,
        };
        self.notices.push(Notice::To(user, offer));
    }
}
