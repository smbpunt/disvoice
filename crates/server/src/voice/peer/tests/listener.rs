//! A participant and their client, which learns from `voice_track` whose voice
//! each line carries, and from the offers which lines are sent.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{SessionDescription, TrackSource, UserId};
use str0m::Rtc;
use str0m::change::SdpOffer;
use str0m::media::{Direction, MediaKind, Mid};

use crate::voice::peer::{Peer, Renegotiation};
use crate::voice::sdp::parse_answer;

pub(super) fn member(id: u64) -> TrackSource {
    let user_id = UserId::new(id).unwrap();
    TrackSource::Member { user_id }
}

pub(super) struct Listener {
    pub(super) peer: Peer,
    client: Rtc,
    /// What the client believes each line carries.
    carried: HashMap<Mid, TrackSource>,
    /// Last offer the client received.
    pub(super) offer: String,
    /// Longest offer, and longest answer.
    pub(super) longest: (usize, usize),
}

impl Listener {
    /// Session open, with the line of the client alone.
    pub(super) fn open(now: Instant) -> Self {
        // The longest candidate the server may announce.
        let address = "[2001:db8:1111:2222:3333:4444:5555:6666]:65535";
        let address: SocketAddr = address.parse().unwrap();
        let config = Rtc::builder().clear_codecs().enable_opus(true, false);
        let mut client = config.build(now);
        let mut changes = client.sdp_api();
        changes.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
        let (offer, pending) = changes.apply().unwrap();
        let crypto = Arc::new(str0m::crypto::from_feature_flags());
        let (peer, answer) = Peer::open(&crypto, address, &offer.to_sdp_string(), now).unwrap();
        let answer = parse_answer(answer.as_str()).unwrap();
        client.sdp_api().accept_answer(pending, answer).unwrap();
        Self {
            peer,
            client,
            carried: HashMap::new(),
            offer: String::new(),
            longest: (0, 0),
        }
    }

    pub(super) fn arrives(&mut self, id: u64) {
        self.peer.tracks_mut().open(member(id));
    }

    pub(super) fn leaves(&mut self, id: u64, now: Instant) {
        self.peer.tracks_mut().stop(member(id), now);
    }

    /// The offer of the server reaches the client; its answer.
    pub(super) fn answers(&mut self, renegotiation: Renegotiation) -> SessionDescription {
        for (source, mid) in renegotiation.opened {
            self.carried.insert(Mid::from(mid.as_str()), source);
        }
        self.offer = renegotiation.sdp.as_str().to_owned();
        let offer = SdpOffer::from_sdp_string(&self.offer).unwrap();
        let answer = self.client.sdp_api().accept_offer(offer).unwrap();
        let answer = SessionDescription::new(answer.to_sdp_string()).unwrap();
        self.longest.0 = self.longest.0.max(self.offer.len());
        self.longest.1 = self.longest.1.max(answer.as_str().len());
        answer
    }

    /// Negotiates until nothing is left to change; the number of offers.
    pub(super) fn settle(&mut self, now: Instant) -> usize {
        let mut offers = 0;
        while let Some(renegotiation) = self.peer.renegotiate(now) {
            let answer = self.answers(renegotiation);
            self.peer.accept_answer(answer.as_str()).unwrap();
            offers += 1;
        }
        offers
    }

    /// The client makes an offer of its own, which the server accepts.
    pub(super) fn offers_again(&mut self) {
        let mut changes = self.client.sdp_api();
        changes.ice_restart(true);
        let (offer, pending) = changes.apply().unwrap();
        let answer = self.peer.accept_offer(&offer.to_sdp_string()).unwrap();
        let answer = parse_answer(answer.as_str()).unwrap();
        let api = self.client.sdp_api();
        api.accept_answer(pending, answer).unwrap();
    }

    /// Is `source` heard, under its own name? The server sends it on a line
    /// that both sides hold open, and that the client gives to `source`.
    pub(super) fn hears(&mut self, source: TrackSource) -> bool {
        let Some(mid) = self.peer.tracks_mut().route(source) else {
            return false;
        };
        let direction = |rtc: &Rtc| rtc.media(mid).map(|media| media.direction());
        direction(self.peer.link().rtc()) == Some(Direction::SendOnly)
            && direction(&self.client) == Some(Direction::RecvOnly)
            && self.carried.get(&mid) == Some(&source)
    }

    /// Lines of the last offer, that of the client included.
    pub(super) fn lines(&self) -> usize {
        let is_line = |line: &&str| line.starts_with("m=");
        self.offer.lines().filter(is_line).count()
    }
}
