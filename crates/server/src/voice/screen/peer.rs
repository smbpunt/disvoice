//! `screen` session of a participant, around a str0m `Link`: H.264 (a
//! single payload type and its RTX) and Opus. The sharer sends their video
//! and sound there; the viewer proposes a video track and an audio track
//! in reception there, whose source the server changes without renegotiating. All
//! offers come from the client; a renegotiation can add a track
//! or change its direction (`MediaChanged`), and the tracks follow.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{
    ErrorCode, H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, SessionDescription,
};
use str0m::change::SdpOffer;
use str0m::config::CryptoProvider;
use str0m::media::{Direction, KeyframeRequestKind, MediaData, MediaKind, Mid, Pt};
use str0m::{Event, Rtc};
use tokio::net::UdpSocket;

use crate::throttle::{Throttle, ThrottlePolicy};
use crate::voice::link::Link;
use crate::voice::peer::MAX_FRAME_BYTES;

/// What the session returns to the screen task.
#[derive(Debug)]
pub(crate) enum PeerEvent {
    /// The session just became able to receive the frame: established
    /// (ICE and DTLS) with its receiving video track, or track added
    /// by a renegotiation of an already established session.
    VideoReady,
    /// The session just became able to receive the frame of the
    /// sharer (established or reopened, with its sending video track).
    SharerReady,
    /// Frame received from the sharer.
    Video(MediaData),
    /// Sound frame received from the sharer, of allowed size and pace.
    Audio(MediaData),
    /// The viewer requests a key frame (PLI or FIR).
    KeyframeRequest,
}

/// `m=` lines negotiated at most: the `screen` session accepts 4, and
/// a renegotiation never removes any.
const MAX_TRACKS: usize = 4;

/// A negotiated `m=` line.
#[derive(Debug, Clone, Copy)]
struct Line {
    mid: Mid,
    kind: MediaKind,
    /// Current direction, seen from the server.
    direction: Direction,
}

/// Negotiated tracks, in the order they were added.
#[derive(Debug, Default, Clone)]
struct Tracks {
    lines: Vec<Line>,
}

impl Tracks {
    /// A track is added (beyond `MAX_TRACKS`, ignored).
    fn added(&mut self, kind: MediaKind, direction: Direction, mid: Mid) {
        if self.lines.len() < MAX_TRACKS && self.lines.iter().all(|line| line.mid != mid) {
            self.lines.push(Line {
                mid,
                kind,
                direction,
            });
        }
    }

    /// A renegotiation changed the direction of a track.
    fn changed(&mut self, mid: Mid, direction: Direction) {
        if let Some(line) = self.lines.iter_mut().find(|line| line.mid == mid) {
            line.direction = direction;
        }
    }

    /// First track of this kind and this direction.
    fn find(&self, kind: MediaKind, direction: Direction) -> Option<Mid> {
        self.lines
            .iter()
            .find(|line| line.kind == kind && line.direction == direction)
            .map(|line| line.mid)
    }

    /// Video track received from the sharer.
    fn video_in(&self) -> Option<Mid> {
        self.find(MediaKind::Video, Direction::RecvOnly)
    }

    /// Audio track received from the sharer.
    fn audio_in(&self) -> Option<Mid> {
        self.find(MediaKind::Audio, Direction::RecvOnly)
    }

    /// Video track sent to the viewer.
    fn video_out(&self) -> Option<Mid> {
        self.find(MediaKind::Video, Direction::SendOnly)
    }

    /// Audio track sent to the viewer.
    fn audio_out(&self) -> Option<Mid> {
        self.find(MediaKind::Audio, Direction::SendOnly)
    }
}

/// What the session can do with the frame, according to its connection and its
/// tracks: receive it (viewer), send it (sharer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Readiness {
    video_out: bool,
    video_in: bool,
}

impl Readiness {
    fn of(connected: bool, tracks: &Tracks) -> Self {
        Self {
            video_out: connected && tracks.video_out().is_some(),
            video_in: connected && tracks.video_in().is_some(),
        }
    }

    /// Returns the events of what just became possible.
    fn push_changes(self, after: Self, events: &mut Vec<PeerEvent>) {
        if after.video_out && !self.video_out {
            events.push(PeerEvent::VideoReady);
        }
        if after.video_in && !self.video_in {
            events.push(PeerEvent::SharerReady);
        }
    }
}

/// Is a share sound frame to be relayed? Of a valid Opus size,
/// and within the audio pace.
fn admits_audio(length: usize) -> bool {
    length <= MAX_FRAME_BYTES
}

/// `screen` session of a participant.
pub(crate) struct ScreenPeer {
    link: Link,
    /// WebSocket session that opened it (seat in voice).
    serial: u64,
    tracks: Tracks,
    connected: bool,
    /// Pace of the received share sound.
    audio: Throttle,
    /// DTLS fingerprint of the offer that opened it: an offer with another
    /// fingerprint comes from a new session of the client.
    remote_fingerprint: Option<String>,
}

impl ScreenPeer {
    /// Opens the session on the offer of the client, given as text and once
    /// checked; returns the answer.
    /// `candidate`: address of the UDP port seen by the client.
    pub(crate) fn open(
        crypto: &Arc<CryptoProvider>,
        candidate: SocketAddr,
        serial: u64,
        (sdp, offer): (&str, SdpOffer),
        now: Instant,
    ) -> Result<(Self, SessionDescription), ErrorCode> {
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
            true,
            H264_PROFILE_LEVEL_ID,
        );
        let config = config.enable_opus(true, false);
        let mut peer = Self {
            link: Link::open(config, crypto, candidate, now)?,
            serial,
            tracks: Tracks::default(),
            connected: false,
            audio: Throttle::new(ThrottlePolicy::MEDIA, now),
            remote_fingerprint: dtls_fingerprint(sdp).map(str::to_owned),
        };
        let answer = peer.accept_offer(offer)?;
        Ok((peer, answer))
    }

    /// Accepts a checked offer of the client (initial or renegotiation);
    /// returns the answer.
    pub(crate) fn accept_offer(
        &mut self,
        offer: SdpOffer,
    ) -> Result<SessionDescription, ErrorCode> {
        let answer = self
            .link
            .rtc()
            .sdp_api()
            .accept_offer(offer)
            .map_err(|_| ErrorCode::InvalidState)?;
        SessionDescription::new(answer.to_sdp_string()).map_err(crate::net::internal)
    }

    /// Does the offer come from another session of the client (new DTLS
    /// fingerprint)? The client reopens its session after a loss that the server
    /// has not seen yet: the old one is then to be replaced, a
    /// renegotiation would not suffice.
    pub(crate) fn is_from_another_session(&self, offer: &str) -> bool {
        dtls_fingerprint(offer) != self.remote_fingerprint.as_deref()
    }

    /// WebSocket session that opened the session.
    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }

    /// str0m session shared with the task loop.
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

    /// Can it receive video? (A write before the connection
    /// would be lost.)
    pub(crate) fn receives_video(&self) -> bool {
        self.is_up() && self.tracks.video_out().is_some()
    }

    /// Can it receive sound?
    pub(crate) fn receives_audio(&self) -> bool {
        self.is_up() && self.tracks.audio_out().is_some()
    }

    /// Established and not lost.
    fn is_up(&self) -> bool {
        self.connected && self.is_alive()
    }

    /// Drains the outputs of the session: sends its datagrams and returns its
    /// events, until the next deadline.
    pub(crate) fn poll(&mut self, socket: &UdpSocket, events: &mut Vec<PeerEvent>) {
        let Self {
            link,
            tracks,
            connected,
            audio,
            ..
        } = self;
        link.poll(socket, |event| match event {
            // The session is alive during `poll`: the state depends only
            // on the connection and the tracks. The "ready" events
            // precede the frames that follow.
            Event::Connected => {
                let before = Readiness::of(*connected, tracks);
                *connected = true;
                before.push_changes(Readiness::of(true, tracks), events);
            }
            Event::MediaAdded(added) => {
                let before = Readiness::of(*connected, tracks);
                tracks.added(added.kind, added.direction, added.mid);
                before.push_changes(Readiness::of(*connected, tracks), events);
            }
            Event::MediaChanged(changed) => {
                let before = Readiness::of(*connected, tracks);
                tracks.changed(changed.mid, changed.direction);
                before.push_changes(Readiness::of(*connected, tracks), events);
            }
            Event::MediaData(data) if Some(data.mid) == tracks.video_in() => {
                events.push(PeerEvent::Video(data));
            }
            Event::MediaData(data)
                if Some(data.mid) == tracks.audio_in()
                    && admits_audio(data.data.len())
                    && audio.try_admit(data.network_time) =>
            {
                events.push(PeerEvent::Audio(data));
            }
            Event::KeyframeRequest(request) if Some(request.mid) == tracks.video_out() => {
                events.push(PeerEvent::KeyframeRequest);
            }
            // Statistics, frames on another track…: ignored.
            _ => {}
        });
    }

    /// Relays a frame of a share on the receiving video track, without
    /// copying it (the payload is shared).
    pub(crate) fn write_video(&mut self, frame: &MediaData) {
        self.write(self.tracks.video_out(), frame);
    }

    /// Relays the sound of a share on the receiving audio track.
    pub(crate) fn write_audio(&mut self, frame: &MediaData) {
        self.write(self.tracks.audio_out(), frame);
    }

    fn write(&mut self, mid: Option<Mid>, frame: &MediaData) {
        let Some(mid) = mid else {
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

    /// Requests a key frame from the sharer (PLI); `false` if their session does not
    /// allow it yet.
    pub(crate) fn request_keyframe(&mut self) -> bool {
        let (true, Some(mid)) = (self.is_up(), self.tracks.video_in()) else {
            return false;
        };
        self.link.rtc().writer(mid).is_some_and(|mut writer| {
            writer
                .request_keyframe(None, KeyframeRequestKind::Pli)
                .is_ok()
        })
    }

    /// Closes the session.
    pub(crate) fn close(&mut self) {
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
