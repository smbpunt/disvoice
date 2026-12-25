//! `screen` session of a participant, around a str0m `Link`: H.264 (a
//! single payload type and its RTX) and Opus. Each line has the role the
//! client gave it: a version or the sound of what they send, or a slot they
//! receive, whose source the server changes without renegotiating. All
//! offers come from the client; each repeats all the roles, and replaces the
//! previous ones.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ErrorCode, H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, OfferedTracks,
    SessionDescription, TrackRole, VideoSlot,
};
use str0m::bwe::{Bitrate, BweKind};
use str0m::change::SdpOffer;
use str0m::config::CryptoProvider;
use str0m::media::{KeyframeRequestKind, MediaData, Mid, Pt};
use str0m::{Event, Rtc};

use super::downlink::{Downlink, Probe};
use super::fit::Desired;
use super::mark::with_marks;
use super::relay::Target;
use super::stream::Content;
use crate::throttle::{Throttle, ThrottlePolicy};
use crate::voice::link::Link;
use crate::voice::outbox::Outbox;
use crate::voice::peer::MAX_FRAME_BYTES;

/// Number of a session among those opened by its task: a frame on its way to
/// a session closed in the meantime does not end up in the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SessionId(pub(super) u64);

/// Packets kept to be sent again, per picture track: at most this many, this
/// old. str0m keeps 3 seconds, which weighs on the memory with many viewers;
/// a second is already late for a live picture. No limit on their share of
/// what is sent, as measured by T164.
const RESEND_PACKETS: usize = 1000;
const RESEND_AGE: Duration = Duration::from_secs(1);

/// Bitrate that the link of a viewer is supposed to allow before anything is
/// known of it (F487), as measured by T164. The first probes correct it within
/// a few round trips.
const INITIAL_ESTIMATE: Bitrate = Bitrate::kbps(6_000);

/// What the session returns to its task.
#[derive(Debug)]
pub(super) enum PeerEvent {
    /// Established (ICE and DTLS): its tracks can carry media.
    Connected,
    /// Frame received on one of its sending tracks; the sound, of allowed
    /// size and pace.
    Media(Content, Arc<MediaData>),
    /// The viewer lost a picture on this slot (PLI or FIR).
    PictureLost(VideoSlot),
    /// New estimate of the link towards the viewer, in kbit/s (F487).
    Estimate(u32),
}

/// Active lines of the last offer and their roles, already checked.
#[derive(Debug, Default)]
struct Tracks {
    lines: Vec<(Mid, TrackRole)>,
}

impl Tracks {
    fn offered(tracks: &OfferedTracks) -> Self {
        let lines = tracks
            .as_slice()
            .iter()
            .map(|track| (Mid::from(track.mid.as_str()), track.role));
        Self {
            lines: lines.collect(),
        }
    }

    fn role(&self, mid: Mid) -> Option<TrackRole> {
        self.lines
            .iter()
            .find(|(line, _)| *line == mid)
            .map(|(_, role)| *role)
    }

    fn mid(&self, role: TrackRole) -> Option<Mid> {
        self.lines
            .iter()
            .find(|(_, line)| *line == role)
            .map(|(mid, _)| *mid)
    }
}

/// Is a share sound frame to be relayed? Of a valid Opus size,
/// and within the audio pace.
fn admits_audio(length: usize) -> bool {
    length <= MAX_FRAME_BYTES
}

/// `screen` session of a participant.
pub(super) struct ScreenPeer {
    link: Link,
    id: SessionId,
    /// WebSocket session that opened it (seat in voice).
    serial: u64,
    tracks: Tracks,
    connected: bool,
    /// Pace of the received share sound.
    audio: Throttle,
    /// DTLS fingerprint of the offer that opened it: an offer with another
    /// fingerprint comes from a new session of the client.
    remote_fingerprint: Option<String>,
    downlink: Downlink,
}

impl ScreenPeer {
    /// Opens the session `id` for the WebSocket session `serial`, without any
    /// track before its first offer. `candidate`: address of the UDP port
    /// seen by the client; `offer`: the text of that offer.
    pub(super) fn open(
        crypto: &Arc<CryptoProvider>,
        candidate: SocketAddr,
        (id, serial): (SessionId, u64),
        offer: &str,
        now: Instant,
    ) -> Result<Self, ErrorCode> {
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
            true,
            H264_PROFILE_LEVEL_ID,
        );
        // The estimate brings the pacing: the pictures leave spread out, the
        // sounds at once. Not smoothed: `fit` has its own delays.
        let config = config
            .enable_bwe(Some(INITIAL_ESTIMATE))
            .set_bwe_smoothing(false);
        let config = with_marks(config.enable_opus(true, false));
        Ok(Self {
            link: Link::open(config, crypto, candidate, now)?,
            id,
            serial,
            tracks: Tracks::default(),
            connected: false,
            audio: Throttle::new(ThrottlePolicy::MEDIA, now),
            remote_fingerprint: dtls_fingerprint(offer).map(str::to_owned),
            downlink: Downlink::default(),
        })
    }

    /// Accepts a checked offer of the client (initial or renegotiation), with
    /// the roles of its lines; returns the answer.
    pub(super) fn accept_offer(
        &mut self,
        offer: SdpOffer,
        roles: &OfferedTracks,
    ) -> Result<SessionDescription, ErrorCode> {
        let answer = self
            .link
            .rtc()
            .sdp_api()
            .accept_offer(offer)
            .map_err(|_| ErrorCode::InvalidState)?;
        let previous = std::mem::replace(&mut self.tracks, Tracks::offered(roles));
        for (mid, role) in &self.tracks.lines {
            if let (TrackRole::View { .. }, None) = (role, previous.role(*mid))
                && let Some(stream) = self.link.rtc().direct_api().stream_tx_by_mid(*mid, None)
            {
                stream.set_rtx_cache(RESEND_PACKETS, RESEND_AGE, None);
            }
        }
        SessionDescription::new(answer.to_sdp_string()).map_err(crate::net::internal)
    }

    /// Tracks that can carry media now: none before the connection (a write
    /// would be lost).
    pub(super) fn usable_tracks(&self) -> Vec<(Mid, TrackRole)> {
        if self.is_up() {
            self.tracks.lines.clone()
        } else {
            Vec::new()
        }
    }

    /// Does the offer come from another session of the client (new DTLS
    /// fingerprint)? The client reopens its session after a loss that the server
    /// has not seen yet: the old one is then to be replaced, a
    /// renegotiation would not suffice.
    pub(super) fn is_from_another_session(&self, offer: &str) -> bool {
        dtls_fingerprint(offer) != self.remote_fingerprint.as_deref()
    }

    /// Number of the session.
    pub(super) fn id(&self) -> SessionId {
        self.id
    }

    /// WebSocket session that opened the session.
    pub(super) fn serial(&self) -> u64 {
        self.serial
    }

    /// str0m session shared with the task loop.
    pub(super) fn link(&mut self) -> &mut Link {
        &mut self.link
    }

    /// Next deadline of the session.
    pub(super) fn deadline(&self) -> Instant {
        let link = self.link.deadline();
        self.downlink
            .deadline()
            .map_or(link, |probe| probe.min(link))
    }

    /// Bitrates to look for on the link of the viewer (F487).
    pub(super) fn desire(&mut self, desired: Desired, now: Instant) {
        self.downlink.desire(desired, now);
        self.set_bitrate(desired.full);
        self.link.timeout(now);
    }

    /// Advances the time of the session, and probes its link again if it is
    /// time to.
    pub(super) fn advance(
        &mut self,
        now: Instant,
        outbox: &mut Outbox,
        events: &mut Vec<PeerEvent>,
    ) {
        self.link.timeout(now);
        match self.downlink.probe(now) {
            None => return,
            // str0m only probes when the desired bitrate grows.
            Some(Probe::Grow(low)) => {
                self.set_bitrate(low);
                self.link.timeout(now);
                self.poll(outbox, events);
            }
            Some(Probe::Restart(kbps)) => {
                tracing::debug!("estimation of a silent link started again at {kbps} kbit/s");
                self.link.rtc().bwe().reset(Bitrate::kbps(kbps.into()));
            }
        }
        self.set_bitrate(self.downlink.desired());
        self.link.timeout(now);
    }

    /// No minimum: str0m would reach it with padding.
    fn set_bitrate(&mut self, desired_kbps: u32) {
        let desired = Bitrate::kbps(u64::from(desired_kbps));
        self.link.rtc().bwe().set_bitrate(Bitrate::ZERO, desired);
    }

    /// Is the session still usable?
    pub(super) fn is_alive(&self) -> bool {
        self.link.is_alive()
    }

    /// Established and not lost.
    fn is_up(&self) -> bool {
        self.connected && self.is_alive()
    }

    /// Drains the outputs of the session: sends its datagrams and returns its
    /// events, until the next deadline.
    pub(super) fn poll(&mut self, outbox: &mut Outbox, events: &mut Vec<PeerEvent>) {
        let Self {
            link,
            tracks,
            connected,
            audio,
            downlink,
            ..
        } = self;
        link.poll(outbox, |event| match event {
            Event::Connected => {
                *connected = true;
                events.push(PeerEvent::Connected);
            }
            Event::MediaData(data) => {
                let Some(content) = tracks.role(data.mid).and_then(Content::of) else {
                    return;
                };
                let admitted = match content {
                    Content::Picture(..) => true,
                    Content::Sound => {
                        admits_audio(data.data.len()) && audio.try_admit(data.network_time)
                    }
                };
                if admitted {
                    events.push(PeerEvent::Media(content, Arc::new(data)));
                }
            }
            Event::KeyframeRequest(request) => {
                if let Some(TrackRole::View { slot }) = tracks.role(request.mid) {
                    events.push(PeerEvent::PictureLost(slot));
                }
            }
            Event::EgressBitrateEstimate(BweKind::Twcc { estimate, .. }) => {
                let kbps = u32::try_from(estimate.as_u64() / 1000).unwrap_or(u32::MAX);
                downlink.estimated(kbps, Instant::now());
                events.push(PeerEvent::Estimate(kbps));
            }
            // Statistics, tracks added…: ignored.
            _ => {}
        });
    }

    /// Relays a picture or a sound to this slot, under its mark, without
    /// copying it (the payload is shared).
    pub(super) fn write(&mut self, content: Content, target: Target, frame: &MediaData) {
        let slot = target.slot;
        let role = match content {
            Content::Picture(..) => TrackRole::View { slot },
            Content::Sound => TrackRole::ViewAudio { slot },
        };
        let Some(mid) = self.tracks.mid(role) else {
            return;
        };
        let Some(writer) = self.link.rtc().writer(mid) else {
            return;
        };
        let Some(pt) = writer.match_params(frame.params) else {
            return;
        };
        let writer = writer.user_extension_value(target.mark);
        let payload = Arc::clone(&frame.data);
        match writer.write(pt, frame.network_time, frame.time, payload) {
            Ok(()) => self.downlink.relayed(),
            Err(error) => tracing::debug!("relaying to track {mid} impossible: {error}"),
        }
    }

    /// Requests a key frame on this sending track (PLI). Not possible: the
    /// next picture that a viewer cannot decode asks again.
    pub(super) fn request_keyframe(&mut self, role: TrackRole) {
        let Some(mid) = self.tracks.mid(role).filter(|_| self.is_up()) else {
            return;
        };
        if let Some(mut writer) = self.link.rtc().writer(mid)
            && let Err(error) = writer.request_keyframe(None, KeyframeRequestKind::Pli)
        {
            tracing::debug!("key frame request on track {mid} impossible: {error}");
        }
    }

    /// Closes the session.
    pub(super) fn close(&mut self) {
        self.link.close();
    }
}

/// DTLS fingerprint of an SDP offer (`a=fingerprint:` line).
fn dtls_fingerprint(sdp: &str) -> Option<&str> {
    sdp.lines()
        .find_map(|line| line.trim_end().strip_prefix("a=fingerprint:"))
}

#[cfg(test)]
mod tests;
