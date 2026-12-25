//! Voice WebRTC session of a participant, around a str0m `Link`. The
//! server is ICE-lite, proposes only Opus, receives one track from the
//! client and sends it the voice of each other member of the channel on a
//! track of its own.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, IceCandidateLine, MediaId, SessionDescription, UserId, ValidationError,
};
use str0m::change::SdpPendingOffer;
use str0m::config::CryptoProvider;
use str0m::media::{Direction, MediaData, MediaTime, Mid};
use str0m::{Event, Rtc};

use super::link::Link;
use super::outbox::Outbox;
use super::sdp::{SdpChanges, parse_answer, parse_voice_offer};
use super::tracks::{OutgoingTracks, Spares};
use crate::throttle::{Throttle, ThrottlePolicy};

/// Maximum size of a relayed frame: an Opus frame is at most
/// 1275 bytes (RFC 6716); beyond that, the packet is ignored.
pub(crate) const MAX_FRAME_BYTES: usize = 1275;

/// Is a frame received from the client to be relayed? Only on their send
/// track, of a valid Opus size, and if they are not muted by an
/// admin (F108).
fn admits_frame(muted: bool, on_incoming_track: bool, length: usize) -> bool {
    !muted && on_incoming_track && length <= MAX_FRAME_BYTES
}

/// What the client must learn after a change of the channel.
pub(crate) struct Renegotiation {
    /// Tracks given: (speaker, `mid`), announced by `voice_track`.
    pub(crate) given: Vec<(UserId, MediaId)>,
    /// SDP offer, if tracks were missing.
    pub(crate) offer: Option<SessionDescription>,
}

/// Offer that cannot go out.
#[derive(Debug, thiserror::Error)]
enum OfferError {
    /// Nothing to negotiate.
    #[error("empty offer")]
    Empty,
    /// Beyond the size of a session description.
    #[error(transparent)]
    OutOfBounds(#[from] ValidationError),
}

/// WebRTC session of a participant.
pub(crate) struct Peer {
    link: Link,
    incoming: Option<Mid>,
    tracks: OutgoingTracks,
    pending: Option<SdpPendingOffer>,
    media: Throttle,
    /// Mic muted by an admin (F108): its frames are dropped here, before
    /// any relay, whatever the client does.
    muted: bool,
}

impl Peer {
    /// Opens the session on the initial offer of the client; returns the answer.
    /// `candidate`: address of the UDP port as seen by the client.
    pub(crate) fn open(
        crypto: &Arc<CryptoProvider>,
        candidate: SocketAddr,
        offer: &str,
        now: Instant,
    ) -> Result<(Self, SessionDescription), ErrorCode> {
        let config = Rtc::builder().clear_codecs().enable_opus(true, false);
        let mut peer = Self {
            link: Link::open(config, crypto, candidate, now)?,
            incoming: None,
            tracks: OutgoingTracks::default(),
            pending: None,
            media: Throttle::new(ThrottlePolicy::MEDIA, now),
            muted: false,
        };
        let answer = peer.accept_offer(offer)?;
        Ok((peer, answer))
    }

    /// Accepts an offer from the client; returns the answer. A server offer
    /// still without an answer is abandoned and will be redone.
    pub(crate) fn accept_offer(&mut self, sdp: &str) -> Result<SessionDescription, ErrorCode> {
        let offer = parse_voice_offer(sdp)?;
        if self.pending.take().is_some() {
            self.tracks.rollback();
        }
        let answer = self
            .link
            .rtc()
            .sdp_api()
            .accept_offer(offer)
            .map_err(|_| ErrorCode::InvalidState)?;
        SessionDescription::new(answer.to_sdp_string()).map_err(crate::net::internal)
    }

    /// Accepts the answer of the client to the server offer. Refused, even
    /// unreadable, it abandons the offer, which can be made again.
    pub(crate) fn accept_answer(&mut self, sdp: &str) -> Result<(), ErrorCode> {
        let pending = self.pending.take();
        let accepted = parse_answer(sdp).and_then(|answer| {
            let pending = pending.ok_or(ErrorCode::InvalidState)?;
            let api = self.link.rtc().sdp_api();
            api.accept_answer(pending, answer)
                .map_err(|_| ErrorCode::InvalidState)
        });
        match accepted {
            Ok(()) => self.tracks.confirm(),
            Err(_) => self.tracks.rollback(),
        }
        accepted
    }

    /// Adds an ICE candidate of the client (at most 16 per session).
    pub(crate) fn add_remote_candidate(
        &mut self,
        line: &IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        self.link.add_remote_candidate(line)
    }

    /// Mutes or unmutes the voice of the participant (F108).
    pub(crate) fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }

    /// Outgoing tracks, to open or close when the channel changes.
    pub(crate) fn tracks_mut(&mut self) -> &mut OutgoingTracks {
        &mut self.tracks
    }

    /// Gives the free tracks to the members without one, then prepares an
    /// offer if some are missing and no offer is already waiting for an
    /// answer.
    pub(crate) fn renegotiate(&mut self) -> Renegotiation {
        let mut given = self.tracks.assign();
        let mut offer = None;
        if self.pending.is_none() && self.tracks.lacks_tracks() {
            // Near the maximum size, the offer goes out without spares.
            let sent = self
                .offer_tracks(Spares::Group)
                .or_else(|_| self.offer_tracks(Spares::None));
            match sent {
                Ok((added, sdp)) => {
                    given.extend(added);
                    offer = Some(sdp);
                }
                // Channel too populated: it will be retried at the next
                // change of the channel.
                Err(error) => tracing::error!("SDP offer not sent: {error}"),
            }
        }
        let given = given
            .into_iter()
            .filter_map(|(source, mid)| Some((source, MediaId::new(mid.to_string()).ok()?)))
            .collect();
        Renegotiation { given, offer }
    }

    /// Offer that adds the missing tracks; out of bounds, it is abandoned,
    /// which cancels it on the str0m side.
    fn offer_tracks(
        &mut self,
        spares: Spares,
    ) -> Result<(Vec<(UserId, Mid)>, SessionDescription), OfferError> {
        let mut changes = SdpChanges(self.link.rtc().sdp_api());
        let added = self.tracks.plan(&mut changes, spares);
        let prepared = changes.0.apply().ok_or(OfferError::Empty);
        let checked = prepared.and_then(|(offer, pending)| {
            let sdp = SessionDescription::new(offer.to_sdp_string())?;
            Ok((sdp, pending))
        });
        match checked {
            Ok((sdp, pending)) => {
                self.pending = Some(pending);
                Ok((added, sdp))
            }
            Err(error) => {
                self.tracks.rollback();
                Err(error)
            }
        }
    }

    /// str0m session shared with the task loop (reception,
    /// deadlines, `ufrag`).
    pub(crate) fn link(&mut self) -> &mut Link {
        &mut self.link
    }

    /// Next deadline of the session.
    pub(crate) fn deadline(&self) -> Instant {
        self.link.deadline()
    }

    /// Is the session still usable?
    pub(crate) fn is_alive(&self) -> bool {
        self.link.is_alive()
    }

    /// Drains the outputs of the session: sends its datagrams and returns the
    /// frames received from the client, until the next deadline.
    pub(crate) fn poll(&mut self, outbox: &mut Outbox, frames: &mut Vec<MediaData>) {
        let Self {
            link,
            incoming,
            media,
            muted,
            ..
        } = self;
        link.poll(outbox, |event| match event {
            Event::MediaAdded(added) => {
                let receiving =
                    matches!(added.direction, Direction::RecvOnly | Direction::SendRecv);
                if receiving && incoming.is_none() {
                    *incoming = Some(added.mid);
                }
            }
            Event::MediaData(data)
                if admits_frame(*muted, Some(data.mid) == *incoming, data.data.len())
                    && media.try_admit(data.network_time) =>
            {
                frames.push(data);
            }
            // The other events (statistics, key frame requests…)
            // do not concern an audio relay.
            _ => {}
        });
    }

    /// Relays to the client a frame of another member, without decoding or
    /// copying it (the payload is shared).
    pub(crate) fn relay(&mut self, source: UserId, frame: &MediaData) {
        let Some((mid, clock)) = self.tracks.route(source) else {
            return;
        };
        let Some(writer) = self.link.rtc().writer(mid) else {
            return;
        };
        let Some(pt) = writer.match_params(frame.params) else {
            return;
        };
        let payload = Arc::clone(&frame.data);
        let time = clock.place(frame.time.numer(), frame.network_time);
        let time = MediaTime::new(time, frame.time.frequency());
        if let Err(error) = writer.write(pt, frame.network_time, time, payload) {
            tracing::debug!("relaying to track {mid} impossible: {error}");
        }
    }

    /// Closes the session.
    pub(crate) fn close(&mut self) {
        self.link.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F108: the voice of a muted user is dropped before the relay.
    #[test]
    fn muted_frames_are_dropped_before_relay() {
        assert!(admits_frame(false, true, 100));
        assert!(!admits_frame(true, true, 100));
        assert!(!admits_frame(false, false, 100));
        assert!(!admits_frame(false, true, MAX_FRAME_BYTES + 1));
    }
}
