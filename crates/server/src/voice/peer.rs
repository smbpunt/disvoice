//! Voice WebRTC session of a participant, around a str0m `Link`. The
//! server is ICE-lite, proposes only Opus, receives one track from the
//! client and sends it one track per other member of the channel, and one for
//! the music that plays there, on lines used again after a departure
//! (`tracks`).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, IceCandidateLine, MediaId, SessionDescription, SpeechRight, TrackSource,
};
use str0m::change::SdpPendingOffer;
use str0m::config::CryptoProvider;
use str0m::format::{Codec, PayloadParams};
use str0m::media::{Direction, Frequency, MediaData, MediaTime, Mid};
use str0m::{Event, Rtc};

use super::link::Link;
use super::music::Beat;
use super::outbox::Outbox;
use super::sdp::{SdpChanges, parse_answer, parse_voice_offer};
use super::tracks::OutgoingTracks;
use crate::throttle::{Throttle, ThrottlePolicy};

/// Maximum size of a relayed frame: an Opus frame is at most
/// 1275 bytes (RFC 6716); beyond that, the packet is ignored.
pub(crate) const MAX_FRAME_BYTES: usize = 1275;

/// What lets the voice of a participant through, or not: two states that never
/// touch each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Gate {
    /// Muted by a moderator (F108).
    muted: bool,
    /// May they speak in their channel (F605)?
    speech: SpeechRight,
}

impl Gate {
    fn is_open(self) -> bool {
        match self.speech {
            SpeechRight::Allowed => !self.muted,
            SpeechRight::ListenOnly => false,
        }
    }
}

/// Is a frame received from the client to be relayed? Only on their send
/// track, of a valid Opus size, if they may speak (F605) and are not muted by a
/// moderator (F108).
fn admits_frame(gate: Gate, on_incoming_track: bool, length: usize) -> bool {
    gate.is_open() && on_incoming_track && length <= MAX_FRAME_BYTES
}

/// Server offer ready to go, and the tracks it opens.
pub(crate) struct Renegotiation {
    /// Tracks opened: (source, `mid`), announced by `voice_track`.
    pub(crate) opened: Vec<(TrackSource, MediaId)>,
    /// SDP offer.
    pub(crate) sdp: SessionDescription,
}

/// WebRTC session of a participant.
pub(crate) struct Peer {
    link: Link,
    incoming: Option<Mid>,
    tracks: OutgoingTracks,
    pending: Option<SdpPendingOffer>,
    media: Throttle,
    /// Closed, the frames are dropped here, before any relay, whatever the
    /// client does.
    gate: Gate,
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
            // Until the relay says what they may do.
            gate: Gate {
                muted: false,
                speech: SpeechRight::ListenOnly,
            },
        };
        let answer = peer.accept_offer(offer)?;
        Ok((peer, answer))
    }

    /// Accepts an offer from the client; returns the answer. A server offer
    /// still without an answer is abandoned and will be redone.
    pub(crate) fn accept_offer(&mut self, sdp: &str) -> Result<SessionDescription, ErrorCode> {
        let offer = parse_voice_offer(sdp)?;
        if self.pending.take().is_some() {
            self.abandon_offer();
        }
        let answer = self
            .link
            .rtc()
            .sdp_api()
            .accept_offer(offer)
            .map_err(|_| ErrorCode::InvalidState)?;
        SessionDescription::new(answer.to_sdp_string()).map_err(crate::net::internal)
    }

    /// Accepts the answer of the client to the server offer.
    pub(crate) fn accept_answer(&mut self, sdp: &str) -> Result<(), ErrorCode> {
        let answer = parse_answer(sdp)?;
        let pending = self.pending.take().ok_or(ErrorCode::InvalidState)?;
        match self.link.rtc().sdp_api().accept_answer(pending, answer) {
            Ok(()) => {
                self.tracks.confirm();
                Ok(())
            }
            Err(_) => {
                self.abandon_offer();
                Err(ErrorCode::InvalidState)
            }
        }
    }

    /// The offer in progress will never be answered: undoes its changes, here
    /// and in str0m, so that the next one carries them again.
    fn abandon_offer(&mut self) {
        let mut session = SdpChanges(self.link.rtc().sdp_api());
        self.tracks.rollback(&mut session);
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
        self.gate.muted = muted;
    }

    /// Lets the participant speak, or only listen (F605).
    pub(crate) fn set_speech(&mut self, speech: SpeechRight) {
        self.gate.speech = speech;
    }

    /// Outgoing tracks, to open or close when the channel changes.
    pub(crate) fn tracks_mut(&mut self) -> &mut OutgoingTracks {
        &mut self.tracks
    }

    /// Prepares an offer if tracks are to be negotiated and no offer
    /// is already waiting for an answer.
    pub(crate) fn renegotiate(&mut self, now: Instant) -> Option<Renegotiation> {
        if self.pending.is_some() || !self.tracks.has_changes() {
            return None;
        }
        let mut changes = SdpChanges(self.link.rtc().sdp_api());
        let planned = self.tracks.plan(&mut changes, now);
        if !planned.without_line.is_empty() {
            let waiting = planned.without_line.len();
            tracing::warn!("no audio line left for {waiting} more: not heard until one is freed");
        }
        let Some((offer, pending)) = changes.0.apply() else {
            // Changes applied without negotiation.
            self.tracks.confirm();
            return None;
        };
        let sdp = match SessionDescription::new(offer.to_sdp_string()) {
            Ok(sdp) => sdp,
            Err(error) => {
                // Out of bounds, which `MAX_LINES` prevents: abandoned, and
                // retried at the next change of the channel.
                tracing::error!("SDP offer not sent: {error}");
                self.abandon_offer();
                return None;
            }
        };
        self.pending = Some(pending);
        let opened = planned
            .opened
            .into_iter()
            .filter_map(|(source, mid)| Some((source, MediaId::new(mid.to_string()).ok()?)))
            .collect();
        Some(Renegotiation { opened, sdp })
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
            gate,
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
                if admits_frame(*gate, Some(data.mid) == *incoming, data.data.len())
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
    pub(crate) fn relay(&mut self, source: TrackSource, frame: &MediaData) {
        let Some(mid) = self.tracks.route(source) else {
            return;
        };
        let Some(writer) = self.link.rtc().writer(mid) else {
            return;
        };
        let Some(pt) = writer.match_params(frame.params) else {
            return;
        };
        let payload = Arc::clone(&frame.data);
        if let Err(error) = writer.write(pt, frame.network_time, frame.time, payload) {
            tracing::debug!("relaying to track {mid} impossible: {error}");
        }
    }

    /// Sends the client a frame of the music of its channel, without copying
    /// it; dropped as long as its track is not negotiated.
    pub(crate) fn play(&mut self, beat: &Beat, wallclock: Instant) {
        let Some(mid) = self.tracks.route(TrackSource::Music) else {
            return;
        };
        let Some(writer) = self.link.rtc().writer(mid) else {
            return;
        };
        let opus = |params: &&PayloadParams| params.spec().codec == Codec::Opus;
        let Some(pt) = writer.payload_params().find(opus).map(PayloadParams::pt) else {
            return;
        };
        let time = MediaTime::new(beat.rtp_time, Frequency::FORTY_EIGHT_KHZ);
        if let Err(error) = writer.write(pt, wallclock, time, beat.frame.shared()) {
            tracing::debug!("music on track {mid} impossible: {error}");
        }
    }

    /// Closes the session.
    pub(crate) fn close(&mut self) {
        self.link.close();
    }
}

#[cfg(test)]
mod tests;
