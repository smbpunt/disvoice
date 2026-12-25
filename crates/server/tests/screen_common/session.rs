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

use disvoice_protocol::{OfferedTrack, TrackRole};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{
    Direction, Frequency, KeyframeRequestKind, MediaData, MediaKind, MediaTime, Mid, Pt,
};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};

use super::frames::{Received, Sound, Stats, Units, read_sound, read_video, sound_frame};
use super::gaps::Packets;
use super::marks::{with_marks, without_reports};
use super::narrow::Narrow;
use super::roles::{line, next_role, offered};
use super::sharing::{Outgoing, Part, Sharing, Track, source_ticks, ticks};
use super::weather::{Weather, open_socket};
use super::{H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, Network, Reports};

/// Datagrams held at most during a renegotiation (beyond that, the
/// test has another problem).
const MAX_HELD: usize = 4096;

/// Deadlines already passed handled in a row.
const MAX_PAST_DEADLINES: u32 = 64;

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
    /// Pictures of the shared source so far.
    ticks: u64,
    /// Next frame of each version it can send.
    outgoing: Vec<Outgoing>,
    audio_sequence: u64,
    pub(super) stats: Arc<Mutex<Stats>>,
}

impl Session {
    pub(super) async fn new(local_ip: IpAddr, part: Part, reports: Reports) -> (Self, RoledOffer) {
        let socket = open_socket(local_ip).await;
        let local = socket.local_addr().unwrap();
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
            true,
            H264_PROFILE_LEVEL_ID,
        );
        let config = config.enable_opus(true, false);
        let config = match reports {
            Reports::Link => config,
            Reports::Nothing => without_reports(config),
        };
        let mut rtc = with_marks(config).build(Instant::now());
        rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
        let mut changes = rtc.sdp_api();
        let mut tracks = Vec::new();
        for role in part.roles() {
            let (kind, direction) = line(role);
            let mid = changes.add_media(kind, direction, None, None, None);
            tracks.push((mid, role));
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
            ticks: 0,
            outgoing: part.outgoing(),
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
        mut orders: mpsc::Receiver<Sharing>,
    ) {
        let mut buffer = vec![0u8; 2048];
        let mut weather = Weather::new(network);
        let mut link = Narrow::default();
        let sharing = match self.part {
            Part::Sharer { sharing, .. } => Some(sharing),
            Part::Viewer | Part::WebcamViewer | Part::WideViewer | Part::Everything => None,
        };
        let mut video_tick = source_ticks(sharing);
        let mut audio_tick = ticks(sharing, Duration::from_millis(20));
        let sends_audio = sharing.is_some_and(|sharing| sharing.audio);
        loop {
            while let Some((source, datagram)) = link.pop(Instant::now()) {
                self.receive(source, &datagram);
            }
            let deadline = self.poll();
            let deadline = link.deadline().map_or(deadline, |due| due.min(deadline));
            if !self.rtc.is_alive() {
                self.stats.lock().unwrap().closed = true;
                return;
            }
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => {
                    let (length, source) = received.unwrap();
                    let datagram = &buffer[..length];
                    if !weather.loses(datagram) {
                        link.push(weather.network(), Instant::now(), source, datagram);
                        self.stats.lock().unwrap().overflowed = link.lost;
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
                Some(sharing) = orders.recv() => {
                    self.change(sharing);
                    video_tick = source_ticks(Some(sharing));
                }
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

    /// Drains str0m until its next deadline. Those already passed (several per
    /// picture) are handled here, as in the server, not at a turn of the task.
    fn poll(&mut self) -> Instant {
        let mut catch_up = MAX_PAST_DEADLINES;
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => {
                    let now = Instant::now();
                    if deadline > now || catch_up == 0 {
                        return deadline;
                    }
                    catch_up -= 1;
                    let _ = self.rtc.handle_input(Input::Timeout(now));
                }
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
            Event::KeyframeRequest(request) => self.on_keyframe_request(request.mid),
            Event::MediaData(data) => match self.role(data.mid) {
                Some(TrackRole::View { slot }) => self.on_picture(slot.get(), &data),
                Some(TrackRole::ViewAudio { slot }) => {
                    if let Some((sharer, sequence, sent)) = read_sound(&data.data) {
                        self.stats.lock().unwrap().audio.push(Sound {
                            sharer,
                            sequence,
                            sent,
                            packets: Packets::of(&data.seq_range),
                            slot: slot.get(),
                            mark: data.ext_vals.user_values.get().copied(),
                            left: data.ext_vals.abs_send_time.expect("departure"),
                            at: Instant::now(),
                        });
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn on_keyframe_request(&mut self, mid: Mid) {
        let role = self.role(mid);
        let Some(outgoing) = self
            .outgoing
            .iter_mut()
            .find(|outgoing| Some(outgoing.role()) == role)
        else {
            return;
        };
        outgoing.owes_keyframe = true;
        let role = outgoing.role();
        let mut stats = self.stats.lock().unwrap();
        match role {
            TrackRole::ShareLight | TrackRole::WebcamLight => stats.light_requests += 1,
            _ => stats.keyframe_requests += 1,
        }
        drop(stats);
        let Part::Sharer { sharing, .. } = self.part else {
            return;
        };
        let sent = sharing.tracks().into_iter().find(|(sent, _)| *sent == role);
        if let (true, Some((_, track))) = (sharing.honest, sent) {
            self.send_picture(role, track);
        }
    }

    /// Notes a picture; one that cannot be decoded calls for a key frame, as
    /// long as they come.
    fn on_picture(&mut self, slot: u64, data: &MediaData) {
        let Some((header, keyframe)) = read_video(&data.data) else {
            return;
        };
        let mut stats = self.stats.lock().unwrap();
        let previous = stats.frames.iter().rev().find(|frame| frame.slot == slot);
        let decodable = keyframe
            || previous.is_some_and(|previous| {
                previous.decodable
                    && previous.line == data.mid
                    && (previous.sharer, previous.kind, previous.version)
                        == (header.sharer, header.kind, header.version)
                    && previous.sequence + 1 == header.sequence
            });
        stats.frames.push(Received {
            sharer: header.sharer,
            kind: header.kind,
            sequence: header.sequence,
            origin: header.origin,
            sent: header.sent,
            packets: Packets::of(&data.seq_range),
            version: header.version,
            slot,
            line: data.mid,
            mark: data.ext_vals.user_values.get().copied(),
            keyframe,
            decodable,
            bytes: data.data.len(),
            units: Units::of(&data.data),
            left: data.ext_vals.abs_send_time.expect("departure"),
            at: Instant::now(),
        });
        drop(stats);
        if !decodable && let Some(mut writer) = self.rtc.writer(data.mid) {
            let _ = writer.request_keyframe(None, KeyframeRequestKind::Pli);
        }
    }

    /// Sends this from now on; each version starts again from a key frame, as
    /// with a new encoder.
    fn change(&mut self, new: Sharing) {
        if let Part::Sharer { sharing, .. } = &mut self.part {
            *sharing = new;
            for outgoing in &mut self.outgoing {
                outgoing.owes_keyframe = true;
            }
        }
    }

    /// Sends a picture of the source, in each version that takes it.
    fn send_video(&mut self) {
        let Part::Sharer { sharing, .. } = self.part else {
            return;
        };
        if !self.connected {
            return;
        }
        let tick = self.ticks;
        self.ticks += 1;
        for (role, track) in sharing.tracks_at(tick) {
            self.send_picture(role, track);
        }
    }

    fn send_picture(&mut self, role: TrackRole, track: Track) {
        let Part::Sharer { sharing, .. } = self.part else {
            return;
        };
        let mut all = self.outgoing.iter_mut();
        let Some(outgoing) = all.find(|outgoing| outgoing.role() == role) else {
            return;
        };
        let frame = outgoing.next(track);
        let time = MediaTime::new(frame.time, Frequency::NINETY_KHZ);
        let bytes = frame.payload.len();
        if self.write(role, time, frame.payload) && role == sharing.full_role() {
            let mut stats = self.stats.lock().unwrap();
            stats.sent.push((Instant::now(), bytes));
            stats.keyframes_sent += u64::from(frame.keyframe);
        }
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
