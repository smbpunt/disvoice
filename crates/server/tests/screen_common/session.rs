//! str0m session of the test client and its loop: reception, sending of the
//! fake frames and sound, renegotiation.
//!
//! During a renegotiation, the client must be able to receive on the
//! tracks it offers as soon as its offer is applied (JSEP): the server
//! relays there as soon as it has answered, before the answer reaches the
//! client. str0m only knows these tracks at the answer and would drop what
//! arrives in the meantime (the key frame requested for the new viewer):
//! the datagrams are held until the answer, then passed to str0m.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use disvoice_protocol::{MediaId, OfferedTrack, TrackRole, VideoSlot, VideoVersion};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{
    Direction, Frequency, KeyframeRequestKind, MediaData, MediaKind, MediaTime, Mid, Pt,
};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};

use super::frames::{Frame, Outgoing, Received, Sound, Stats, read_sound, read_video, sound_frame};
use super::marks::with_marks;
use super::weather::Weather;
use super::{
    H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, Network, Part, Sharing,
};

/// Datagrams held at most during a renegotiation (beyond that, the
/// test has another problem).
const MAX_HELD: usize = 4096;

/// Offer of the client and the role of each of its active lines.
pub(super) type RoledOffer = (String, Vec<OfferedTrack>);

/// Tracks to stop then to add per renegotiation; the offer comes back through
/// `reply`.
pub(super) struct Renegotiation {
    pub(super) stopped: Vec<TrackRole>,
    pub(super) media: Vec<(MediaKind, Direction)>,
    pub(super) reply: oneshot::Sender<RoledOffer>,
}

/// str0m session of the client and its socket.
pub(super) struct Session {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    pending: Option<SdpPendingOffer>,
    part: Part,
    /// Every line and its role, those of the first offer then those added.
    tracks: Vec<(Mid, TrackRole)>,
    /// Datagrams that arrived during a renegotiation, passed to str0m after
    /// the answer: source and content.
    held: Vec<(SocketAddr, Vec<u8>)>,
    connected: bool,
    /// Next frame of each version sent.
    full: Outgoing,
    light: Outgoing,
    audio_sequence: u64,
    pub(super) stats: Arc<Mutex<Stats>>,
}

impl Session {
    pub(super) async fn new(local_ip: IpAddr, part: Part) -> (Self, RoledOffer) {
        let socket = UdpSocket::bind((local_ip, 0)).await.unwrap();
        let local = socket.local_addr().unwrap();
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
            true,
            H264_PROFILE_LEVEL_ID,
        );
        let mut rtc = with_marks(config.enable_opus(true, false)).build(Instant::now());
        rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
        let mut changes = rtc.sdp_api();
        let mut tracks = Vec::new();
        for (kind, direction) in part.media() {
            let mid = changes.add_media(kind, direction, None, None, None);
            tracks.push((mid, next_role(&tracks, kind, direction)));
        }
        let (offer, pending) = changes.apply().unwrap();
        let offer = (offer.to_sdp_string(), offered(&tracks));
        let session = Self {
            rtc,
            socket,
            local,
            pending: Some(pending),
            part,
            tracks,
            held: Vec::new(),
            connected: false,
            full: Outgoing::default(),
            light: Outgoing::default(),
            audio_sequence: 0,
            stats: Arc::default(),
        };
        (session, offer)
    }

    pub(super) async fn run(
        mut self,
        mut answers: mpsc::Receiver<String>,
        mut renegotiations: mpsc::Receiver<Renegotiation>,
        network: watch::Receiver<Network>,
    ) {
        let mut buffer = vec![0u8; 2048];
        let mut weather = Weather::new(network);
        let mut audio_tick = tokio::time::interval(Duration::from_millis(20));
        let sharing = match self.part {
            Part::Sharer { sharing, .. } => Some(sharing),
            Part::Viewer | Part::WideViewer | Part::Everything => None,
        };
        let fps = sharing.map_or(1, |sharing| sharing.fps);
        let mut video_tick = tokio::time::interval(Duration::from_secs(1) / fps);
        let sends_audio = sharing.is_some_and(|sharing| sharing.audio);
        loop {
            let deadline = self.poll();
            if !self.rtc.is_alive() {
                self.stats.lock().unwrap().closed = true;
                return;
            }
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => {
                    let (length, source) = received.unwrap();
                    if !weather.loses(&buffer[..length]) {
                        self.receive(source, &buffer[..length]);
                    }
                }
                answer = answers.recv() => match answer {
                    Some(sdp) => self.accept_answer(&sdp),
                    None => {
                        let _ = self.rtc.close();
                        self.poll();
                        return;
                    }
                },
                Some(request) = renegotiations.recv() => self.renegotiate(request),
                _ = video_tick.tick(), if sharing.is_some() => self.send_video(),
                _ = audio_tick.tick(), if sends_audio => self.send_audio(),
                () = tokio::time::sleep_until(deadline.into()) => {
                    let _ = self.rtc.handle_input(Input::Timeout(Instant::now()));
                }
            }
        }
    }

    /// Passes a datagram to str0m, or holds it if a renegotiation of
    /// the established session awaits its answer.
    fn receive(&mut self, source: SocketAddr, datagram: &[u8]) {
        if self.connected && self.pending.is_some() {
            assert!(self.held.len() < MAX_HELD, "renegotiation without answer");
            self.held.push((source, datagram.to_vec()));
            return;
        }
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, datagram) {
            let _ = self
                .rtc
                .handle_input(Input::Receive(Instant::now(), receive));
        }
    }

    /// Applies the server answer, then passes to str0m what was
    /// held during the renegotiation, in order of arrival.
    fn accept_answer(&mut self, sdp: &str) {
        let answer = SdpAnswer::from_sdp_string(sdp).unwrap();
        let pending = self.pending.take().unwrap();
        self.rtc.sdp_api().accept_answer(pending, answer).unwrap();
        for (source, datagram) in std::mem::take(&mut self.held) {
            self.receive(source, &datagram);
        }
    }

    fn renegotiate(&mut self, request: Renegotiation) {
        let mut changes = self.rtc.sdp_api();
        self.tracks.retain(|(mid, role)| {
            let stopped = request.stopped.contains(role);
            if stopped {
                changes.set_direction(*mid, Direction::Inactive);
            }
            !stopped
        });
        for (kind, direction) in request.media {
            let mid = changes.add_media(kind, direction, None, None, None);
            let role = next_role(&self.tracks, kind, direction);
            self.tracks.push((mid, role));
        }
        let (offer, pending) = changes.apply().unwrap();
        self.pending = Some(pending);
        let _ = request
            .reply
            .send((offer.to_sdp_string(), offered(&self.tracks)));
    }

    fn poll(&mut self) -> Instant {
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => return deadline,
                Ok(Output::Transmit(transmit)) => {
                    let _ = self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination);
                }
                Ok(Output::Event(event)) => self.on_event(event),
                Err(_) => self.rtc.disconnect(),
            }
        }
        Instant::now() + Duration::from_millis(100)
    }

    fn role(&self, mid: Mid) -> Option<TrackRole> {
        let line = self.tracks.iter().find(|(line, _)| *line == mid);
        line.map(|(_, role)| *role)
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Connected => {
                self.connected = true;
                self.stats.lock().unwrap().connected = true;
            }
            Event::KeyframeRequest(request) => {
                let mut stats = self.stats.lock().unwrap();
                if self.role(request.mid) == Some(TrackRole::ShareLight) {
                    self.light.owes_keyframe = true;
                    stats.light_requests += 1;
                } else {
                    self.full.owes_keyframe = true;
                    stats.keyframe_requests += 1;
                }
            }
            Event::MediaData(data) => match self.role(data.mid) {
                Some(TrackRole::View { slot }) => self.on_picture(slot.get(), &data),
                Some(TrackRole::ViewAudio { slot }) => {
                    if let Some((sharer, sequence)) = read_sound(&data.data) {
                        self.stats.lock().unwrap().audio.push(Sound {
                            sharer,
                            sequence,
                            slot: slot.get(),
                            mark: data.ext_vals.user_values.get().copied(),
                            at: Instant::now(),
                        });
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Notes a picture; one that cannot be decoded calls for a key frame, as
    /// long as they come.
    fn on_picture(&mut self, slot: u64, data: &MediaData) {
        let Some((sharer, sequence, version, keyframe)) = read_video(&data.data) else {
            return;
        };
        let mut stats = self.stats.lock().unwrap();
        let previous = stats.frames.iter().rev().find(|frame| frame.slot == slot);
        let decodable = keyframe
            || previous.is_some_and(|previous| {
                previous.decodable
                    && previous.line == data.mid
                    && (previous.sharer, previous.version) == (sharer, version)
                    && previous.sequence + 1 == sequence
            });
        stats.frames.push(Received {
            sharer,
            sequence,
            version,
            slot,
            line: data.mid,
            mark: data.ext_vals.user_values.get().copied(),
            keyframe,
            decodable,
            bytes: data.data.len(),
            at: Instant::now(),
        });
        drop(stats);
        if !decodable && let Some(mut writer) = self.rtc.writer(data.mid) {
            let _ = writer.request_keyframe(None, KeyframeRequestKind::Pli);
        }
    }

    fn send_video(&mut self) {
        let Part::Sharer { user, sharing } = self.part else {
            return;
        };
        if !self.connected {
            return;
        }
        let Sharing {
            kbps, light, fps, ..
        } = sharing;
        let bytes = usize::try_from(kbps * 1000 / 8 / 30).unwrap();
        let frame = self.full.next(user, VideoVersion::Full, bytes);
        let (size, keyframe) = (frame.payload.len(), frame.keyframe);
        if self.write_picture(TrackRole::ShareFull, frame, fps) {
            let mut stats = self.stats.lock().unwrap();
            stats.sent.push((Instant::now(), size));
            stats.keyframes_sent += u64::from(keyframe);
        }
        if light {
            let frame = self.light.next(user, VideoVersion::Light, bytes / 4);
            self.write_picture(TrackRole::ShareLight, frame, fps);
        }
    }

    fn write_picture(&mut self, role: TrackRole, frame: Frame, fps: u32) -> bool {
        let ticks = frame.sequence * 90_000 / u64::from(fps);
        let time = MediaTime::new(ticks, Frequency::NINETY_KHZ);
        self.write(role, time, frame.payload)
    }

    fn send_audio(&mut self) {
        let Part::Sharer { user, .. } = self.part else {
            return;
        };
        if !self.connected {
            return;
        }
        let payload = sound_frame(user, self.audio_sequence);
        let time = MediaTime::new(self.audio_sequence * 960, Frequency::FORTY_EIGHT_KHZ);
        self.audio_sequence += 1;
        self.write(TrackRole::ShareAudio, time, payload);
    }

    fn write(&mut self, role: TrackRole, time: MediaTime, payload: Vec<u8>) -> bool {
        let mid = self.tracks.iter().find(|(_, line)| *line == role);
        let Some(writer) = mid.and_then(|(mid, _)| self.rtc.writer(*mid)) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        writer.write(pt, Instant::now(), time, payload).is_ok()
    }
}

/// Role of a new line: the first one free among those of its kind and its
/// direction.
fn next_role(tracks: &[(Mid, TrackRole)], kind: MediaKind, direction: Direction) -> TrackRole {
    let mut roles: Vec<TrackRole> = match (kind, direction) {
        (MediaKind::Video, Direction::RecvOnly) => (0..19)
            .map(|index| TrackRole::View { slot: slot(index) })
            .collect(),
        (MediaKind::Audio, Direction::RecvOnly) => (0..3)
            .map(|index| TrackRole::ViewAudio { slot: slot(index) })
            .collect(),
        (MediaKind::Video, _) => vec![
            TrackRole::ShareFull,
            TrackRole::ShareLight,
            TrackRole::WebcamFull,
            TrackRole::WebcamLight,
        ],
        (MediaKind::Audio, _) => vec![TrackRole::ShareAudio],
    };
    roles.retain(|role| tracks.iter().all(|(_, taken)| taken != role));
    roles[0]
}

fn slot(index: u64) -> VideoSlot {
    VideoSlot::new(index).unwrap()
}

/// These lines as an offer names them.
fn offered(tracks: &[(Mid, TrackRole)]) -> Vec<OfferedTrack> {
    let track = |(mid, role): &(Mid, TrackRole)| OfferedTrack {
        mid: MediaId::new(mid.to_string()).unwrap(),
        role: *role,
    };
    tracks.iter().map(track).collect()
}
