//! Multi-track media client of the load test, to be taken over by T182
//! (`disvoice-cli loadtest`): one str0m session on its own UDP socket, that
//! publishes any number of fake videos and sounds and receives any number of
//! views, behind a simulated link.
//!
//! It knows nothing about the signaling: [`Client::open`] returns an SDP
//! offer with the role of each track, [`Client::answer`] takes the answer.
//! Everything received is logged ([`Arrival`]); the statistics are computed
//! afterwards by the caller.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow};
use disvoice_protocol::{H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE};
use serde::{Deserialize, Serialize};
use str0m::bwe::{Bitrate, BweKind};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{Direction, Frequency, KeyframeRequestKind, MediaData, MediaKind, MediaTime};
use str0m::media::{Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};

use crate::mark::{MARK_ID, Mark, mark_extension};
use crate::picture::{self, Header, now_us};
use crate::shaper::{LinkProfile, Shaper};

const DATAGRAM_BUFFER: usize = 2048;
/// Datagrams read in a row before looking at the rest.
const RECEIVE_BATCH: usize = 256;
const RAMP_STEP: Duration = Duration::from_millis(400);
const SOUND_INTERVAL: Duration = Duration::from_millis(20);
/// Same limit as the real client (`WatchGate`).
const REQUEST_INTERVAL: Duration = Duration::from_millis(500);

/// Role of a track, as in protocol 12, plus the two of the `voice` session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    ShareFull,
    ShareLight,
    ShareAudio,
    WebcamFull,
    WebcamLight,
    View(u8),
    ViewAudio(u8),
    /// Voice sent.
    Mic,
    /// Voice of this user, received.
    Hear(u32),
}

impl Role {
    fn kind(self) -> MediaKind {
        match self {
            Self::ShareFull
            | Self::ShareLight
            | Self::WebcamFull
            | Self::WebcamLight
            | Self::View(_) => MediaKind::Video,
            Self::ShareAudio | Self::ViewAudio(_) | Self::Mic | Self::Hear(_) => MediaKind::Audio,
        }
    }

    /// Direction, seen from the client.
    fn direction(self) -> Direction {
        match self {
            Self::View(_) | Self::ViewAudio(_) | Self::Hear(_) => Direction::RecvOnly,
            _ => Direction::SendOnly,
        }
    }

    /// Number written in the fake pictures.
    pub fn track(self) -> u8 {
        match self {
            Self::ShareFull => 1,
            Self::ShareLight => 2,
            Self::ShareAudio => 3,
            Self::WebcamFull => 4,
            Self::WebcamLight => 5,
            Self::Mic => 6,
            Self::View(_) | Self::ViewAudio(_) | Self::Hear(_) => 0,
        }
    }
}

/// Fake video to publish.
#[derive(Debug, Clone, Copy)]
pub struct VideoSpec {
    pub size: (u32, u32),
    pub fps: u32,
    pub kbps: u32,
    /// Size of a key frame, in average pictures.
    pub keyframe_weight: u32,
    /// Does the bitrate follow the bandwidth estimate, like the real
    /// encoder (`Pacing`: 85 % of it)?
    pub adaptive: bool,
    /// Climb by steps: first bitrate in kbit/s, multiplied by 1.5 every
    /// `RAMP_STEP`.
    pub ramp_from: Option<u32>,
}

/// What a track publishes.
#[derive(Debug, Clone, Copy)]
pub enum Media {
    Video(VideoSpec),
    /// Opus frame of this size every 20 ms.
    Sound(usize),
}

/// Session settings.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub user: u32,
    pub local_ip: IpAddr,
    /// `enable_bwe` with this first estimate; `None` for a voice session.
    pub first_estimate_kbps: Option<u32>,
    /// Receive buffer of the socket; `None`: the one of the system.
    pub receive_buffer: Option<usize>,
    /// `set_reordering_size_video`: at least the packets of the largest key
    /// frame, or a shuffled one is lost.
    pub reordering_packets: usize,
}

/// Picture or sound received.
#[derive(Debug, Clone, Copy)]
pub struct Arrival {
    pub at_us: u64,
    pub role: Role,
    pub mark: Option<u8>,
    pub header: Header,
    pub keyframe: bool,
    pub contiguous: bool,
    /// Would the real client show it (right mark, decodable)?
    pub shown: bool,
    pub bytes: u32,
}

/// All that happened in a session.
#[derive(Debug, Default)]
pub struct Log {
    pub connected: bool,
    pub closed: bool,
    pub arrivals: Vec<Arrival>,
    /// Upstream estimates: time and kbit/s.
    pub estimates: Vec<(u64, u32)>,
    /// Key frame requests received from the server.
    pub requests: Vec<(u64, Role)>,
    /// Key frame requests sent to the server.
    pub asked: Vec<(u64, Role)>,
    /// Pictures and sounds published, by role.
    pub published: HashMap<Role, u64>,
    pub published_bytes: HashMap<Role, u64>,
    /// Datagrams dropped by the simulated link (up, down).
    pub dropped: (u64, u64),
    /// Datagrams refused by the socket.
    pub refused: u64,
    pub datagrams_in: u64,
    pub bytes_in: u64,
}

enum Command {
    Open(Vec<Role>, oneshot::Sender<anyhow::Result<Offer>>),
    Answer(String, oneshot::Sender<anyhow::Result<()>>),
    Publish(Role, Option<Media>),
    SwapSource(Role),
    Expect(u8, Option<u8>),
    AskKeyframes,
    Bitrate(u32, u32),
    Link(LinkProfile, LinkProfile),
    Close,
}

/// SDP offer and the role of each of its tracks (all of them, old ones too).
#[derive(Debug, Clone)]
pub struct Offer {
    pub sdp: String,
    pub roles: Vec<(String, Role)>,
}

/// Handle of a running session.
#[derive(Clone)]
pub struct Client {
    commands: mpsc::UnboundedSender<Command>,
    log: Arc<Mutex<Log>>,
}

impl Client {
    /// Starts a session without any track.
    pub async fn start(settings: Settings) -> anyhow::Result<Self> {
        let socket = UdpSocket::bind((settings.local_ip, 0)).await?;
        if let Some(bytes) = settings.receive_buffer {
            socket2::SockRef::from(&socket).set_recv_buffer_size(bytes)?;
        }
        let log = Arc::new(Mutex::new(Log::default()));
        let task = Task::new(socket, settings, Arc::clone(&log))?;
        let (commands, receiver) = mpsc::unbounded_channel();
        tokio::spawn(task.run(receiver));
        Ok(Self { commands, log })
    }

    /// Adds these tracks, in one offer.
    pub async fn open(&self, roles: Vec<Role>) -> anyhow::Result<Offer> {
        let (reply, done) = oneshot::channel();
        self.send(Command::Open(roles, reply));
        done.await?
    }

    /// Answer of the server to the last offer.
    pub async fn answer(&self, sdp: String) -> anyhow::Result<()> {
        let (reply, done) = oneshot::channel();
        self.send(Command::Answer(sdp, reply));
        done.await?
    }

    /// Publishes on a track, or stops.
    pub fn publish(&self, role: Role, media: Option<Media>) {
        self.send(Command::Publish(role, media));
    }

    /// The next picture of this track comes from another source.
    pub fn swap_source(&self, role: Role) {
        self.send(Command::SwapSource(role));
    }

    /// Mark expected on a slot from now on; `None`: any.
    pub fn expect(&self, slot: u8, mark: Option<u8>) {
        self.send(Command::Expect(slot, mark));
    }

    /// Asks for a key frame on every view, right now.
    pub fn ask_keyframes(&self) {
        self.send(Command::AskKeyframes);
    }

    /// `rtc.bwe().set_bitrate(minimum, desired)`, in kbit/s.
    pub fn set_bitrate(&self, minimum: u32, desired: u32) {
        self.send(Command::Bitrate(minimum, desired));
    }

    /// Simulated link, up and down.
    pub fn set_link(&self, up: LinkProfile, down: LinkProfile) {
        self.send(Command::Link(up, down));
    }

    pub fn close(&self) {
        self.send(Command::Close);
    }

    pub fn log(&self) -> MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Waits until the session is established.
    pub async fn connected(&self) -> anyhow::Result<()> {
        for _ in 0..1000 {
            if self.log().connected {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        Err(anyhow!("session not established after 10 s"))
    }

    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}

struct Track {
    mid: Mid,
    media: Option<Media>,
    next: Instant,
    /// Start of the current publication.
    started: Instant,
    /// First instant of the RTP clock of the track.
    origin: Instant,
    sequence: u64,
    source: u32,
    keyframe_due: bool,
    /// Bytes of the last key frame still to be saved on the next pictures.
    debt: usize,
}

#[derive(Default)]
struct View {
    mark: Option<u8>,
    decodable: bool,
    asked_at: Option<Instant>,
}

struct Task {
    settings: Settings,
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    pending: Option<(SdpPendingOffer, Vec<(Mid, Role)>)>,
    roles: HashMap<Mid, Role>,
    order: Vec<Mid>,
    tracks: HashMap<Role, Track>,
    views: HashMap<u8, View>,
    up: Shaper,
    down: Shaper,
    estimate_kbps: Option<u32>,
    log: Arc<Mutex<Log>>,
    open: bool,
}

impl Task {
    fn new(socket: UdpSocket, settings: Settings, log: Arc<Mutex<Log>>) -> anyhow::Result<Self> {
        let local = socket.local_addr()?;
        let mut config = Rtc::builder()
            .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
            .set_extension(MARK_ID, mark_extension())
            .set_reordering_size_video(settings.reordering_packets)
            .clear_codecs()
            .enable_opus(true, false);
        if let Some(kbps) = settings.first_estimate_kbps {
            config = config.enable_bwe(Some(Bitrate::kbps(u64::from(kbps))));
            config.codec_config().add_h264(
                Pt::from(H264_PAYLOAD_TYPE),
                Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
                true,
                H264_PROFILE_LEVEL_ID,
            );
        }
        let mut rtc = config.build(Instant::now());
        rtc.add_local_candidate(Candidate::host(local, "udp")?);
        let seed = u64::from(settings.user) << 16;
        Ok(Self {
            settings,
            rtc,
            socket,
            local,
            pending: None,
            roles: HashMap::new(),
            order: Vec::new(),
            tracks: HashMap::new(),
            views: HashMap::new(),
            up: Shaper::new(seed | 1),
            down: Shaper::new(seed | 2),
            estimate_kbps: None,
            log,
            open: true,
        })
    }

    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<Command>) {
        let mut buffer = vec![0u8; DATAGRAM_BUFFER];
        while self.open && self.rtc.is_alive() {
            let now = Instant::now();
            self.publish_due(now);
            self.deliver_due(now);
            let deadline = self.poll();
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => {
                    let mut next = received.ok();
                    let mut count = 0;
                    while let Some((length, source)) = next {
                        self.on_datagram(source, &buffer[..length]);
                        count += 1;
                        if count == RECEIVE_BATCH {
                            break;
                        }
                        next = self.socket.try_recv_from(&mut buffer).ok();
                    }
                }
                command = commands.recv() => match command {
                    Some(command) => self.execute(command),
                    None => break,
                },
                () = tokio::time::sleep_until(deadline.into()) => {}
            }
        }
        let _ = self.rtc.close();
        self.poll();
        self.log().closed = true;
    }

    fn log(&self) -> MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn execute(&mut self, command: Command) {
        let now = Instant::now();
        match command {
            Command::Open(roles, reply) => {
                let _ = reply.send(self.offer(&roles));
            }
            Command::Answer(sdp, reply) => {
                let _ = reply.send(self.accept(&sdp));
            }
            Command::Publish(role, media) => {
                if let Some(track) = self.tracks.get_mut(&role) {
                    track.media = media;
                    track.next = now;
                    track.started = now;
                    track.keyframe_due = true;
                }
            }
            Command::SwapSource(role) => {
                if let Some(track) = self.tracks.get_mut(&role) {
                    track.source += 1;
                    track.keyframe_due = true;
                }
            }
            Command::Expect(slot, mark) => {
                let view = self.views.entry(slot).or_default();
                if view.mark != mark {
                    *view = View {
                        mark,
                        ..View::default()
                    };
                }
            }
            Command::AskKeyframes => {
                let slots: Vec<u8> = self.views.keys().copied().collect();
                for slot in slots {
                    self.ask_keyframe(slot);
                }
            }
            Command::Bitrate(minimum, desired) => self.rtc.bwe().set_bitrate(
                Bitrate::kbps(u64::from(minimum)),
                Bitrate::kbps(u64::from(desired)),
            ),
            Command::Link(up, down) => {
                self.up.set(up);
                self.down.set(down);
            }
            Command::Close => self.open = false,
        }
    }

    fn offer(&mut self, roles: &[Role]) -> anyhow::Result<Offer> {
        let mut changes = self.rtc.sdp_api();
        let added: Vec<(Mid, Role)> = roles
            .iter()
            .map(|role| {
                let mid = changes.add_media(role.kind(), role.direction(), None, None, None);
                (mid, *role)
            })
            .collect();
        let (offer, pending) = changes.apply().context("empty offer")?;
        let known = self.order.iter().map(|mid| (*mid, self.roles[mid]));
        let roles = known
            .chain(added.iter().copied())
            .map(|(mid, role)| (mid.to_string(), role))
            .collect();
        self.pending = Some((pending, added));
        Ok(Offer {
            sdp: offer.to_sdp_string(),
            roles,
        })
    }

    fn accept(&mut self, sdp: &str) -> anyhow::Result<()> {
        let (pending, added) = self.pending.take().context("no pending offer")?;
        let answer = SdpAnswer::from_sdp_string(sdp)?;
        self.rtc.sdp_api().accept_answer(pending, answer)?;
        let now = Instant::now();
        for (mid, role) in added {
            self.roles.insert(mid, role);
            self.order.push(mid);
            match role {
                Role::View(slot) | Role::ViewAudio(slot) => {
                    self.views.entry(slot).or_default();
                }
                Role::Hear(_) => {}
                _ => {
                    let track = Track {
                        mid,
                        media: None,
                        next: now,
                        started: now,
                        origin: now,
                        sequence: 0,
                        source: 1,
                        keyframe_due: true,
                        debt: 0,
                    };
                    self.tracks.insert(role, track);
                }
            }
        }
        Ok(())
    }

    fn on_datagram(&mut self, source: SocketAddr, data: &[u8]) {
        let now = Instant::now();
        {
            let mut log = self.log();
            log.datagrams_in += 1;
            log.bytes_in += data.len() as u64;
        }
        if self.down.is_idle() {
            self.receive(now, source, data);
        } else {
            self.down.push(now, source, data.to_vec());
        }
    }

    fn receive(&mut self, now: Instant, source: SocketAddr, data: &[u8]) {
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, data) {
            self.handle(Input::Receive(now, receive));
            self.poll();
        }
    }

    /// What leaves the simulated links.
    fn deliver_due(&mut self, now: Instant) {
        while let Some((source, data)) = self.down.pop(now) {
            self.receive(now, source, &data);
        }
        while let Some((destination, data)) = self.up.pop(now) {
            self.emit(destination, &data);
        }
        let dropped = (self.up.dropped, self.down.dropped);
        if dropped != (0, 0) {
            self.log().dropped = dropped;
        }
    }

    fn emit(&mut self, destination: SocketAddr, data: &[u8]) {
        if self.socket.try_send_to(data, destination).is_err() {
            self.log().refused += 1;
        }
    }

    fn handle(&mut self, input: Input) {
        if self.rtc.handle_input(input).is_err() {
            self.rtc.disconnect();
        }
    }

    /// Drains the session; returns when to wake up.
    fn poll(&mut self) -> Instant {
        let deadline = loop {
            if !self.rtc.is_alive() {
                return Instant::now();
            }
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => {
                    // The pacer asks for one timeout per datagram: serving a
                    // deadline already due here avoids one trip through the
                    // runtime for each.
                    let now = Instant::now();
                    if deadline > now {
                        break deadline;
                    }
                    self.handle(Input::Timeout(now));
                }
                Ok(Output::Transmit(transmit)) => {
                    if self.up.is_idle() {
                        self.emit(transmit.destination, &transmit.contents);
                    } else {
                        let data = transmit.contents.to_vec();
                        self.up.push(Instant::now(), transmit.destination, data);
                    }
                }
                Ok(Output::Event(event)) => self.on_event(event),
                Err(_) => self.rtc.disconnect(),
            }
        };
        let tracks = self.tracks.values();
        tracks
            .filter(|track| track.media.is_some())
            .map(|track| track.next)
            .chain(self.up.deadline())
            .chain(self.down.deadline())
            .fold(deadline, Instant::min)
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Connected => self.log().connected = true,
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                self.rtc.disconnect();
            }
            Event::KeyframeRequest(request) => {
                let Some(role) = self.roles.get(&request.mid).copied() else {
                    return;
                };
                if let Some(track) = self.tracks.get_mut(&role) {
                    track.keyframe_due = true;
                }
                self.log().requests.push((now_us(), role));
            }
            Event::EgressBitrateEstimate(
                BweKind::Twcc { estimate, .. } | BweKind::Remb { estimate, .. },
            ) => {
                let kbps = (estimate.as_u64() / 1000) as u32;
                self.estimate_kbps = Some(kbps);
                self.log().estimates.push((now_us(), kbps));
            }
            Event::MediaData(data) => self.on_media(&data),
            _ => {}
        }
    }

    fn on_media(&mut self, data: &MediaData) {
        let Some(role) = self.roles.get(&data.mid).copied() else {
            return;
        };
        let Some(header) = picture::read(&data.data) else {
            return;
        };
        let mark = data.ext_vals.user_values.get::<Mark>().map(|mark| mark.0);
        let keyframe = role.kind() == MediaKind::Video && data.is_keyframe();
        let shown = match role {
            Role::View(slot) => self.judge_picture(slot, mark, keyframe, data.contiguous),
            Role::ViewAudio(slot) => {
                let view = self.views.entry(slot).or_default();
                view.mark.is_none() || view.mark == mark
            }
            _ => true,
        };
        self.log().arrivals.push(Arrival {
            at_us: now_us(),
            role,
            mark,
            header,
            keyframe,
            contiguous: data.contiguous,
            shown,
            bytes: data.data.len() as u32,
        });
    }

    /// Same rules as the real client: nothing before a key frame, a gap asks
    /// for a new one; a wrong mark is not for this view.
    fn judge_picture(
        &mut self,
        slot: u8,
        mark: Option<u8>,
        keyframe: bool,
        contiguous: bool,
    ) -> bool {
        let view = self.views.entry(slot).or_default();
        if view.mark.is_some() && view.mark != mark {
            return false;
        }
        if keyframe {
            view.decodable = true;
        } else if !contiguous {
            view.decodable = false;
        }
        if view.decodable {
            return true;
        }
        let quiet = view
            .asked_at
            .is_none_or(|at| at.elapsed() >= REQUEST_INTERVAL);
        if quiet {
            self.ask_keyframe(slot);
        }
        false
    }

    fn ask_keyframe(&mut self, slot: u8) {
        let role = Role::View(slot);
        let Some(mid) = self.order.iter().find(|mid| self.roles[mid] == role) else {
            return;
        };
        if let Some(mut writer) = self.rtc.writer(*mid)
            && writer
                .request_keyframe(None, KeyframeRequestKind::Pli)
                .is_ok()
        {
            self.views.entry(slot).or_default().asked_at = Some(Instant::now());
            self.log().asked.push((now_us(), role));
        }
    }

    fn publish_due(&mut self, now: Instant) {
        let due: Vec<Role> = self
            .tracks
            .iter()
            .filter(|(_, track)| track.media.is_some() && track.next <= now)
            .map(|(role, _)| *role)
            .collect();
        for role in due {
            self.publish(role, now);
        }
    }

    /// Bitrate of what goes before the full versions: sounds and light
    /// versions, in kbit/s.
    fn reserved_kbps(&self) -> u32 {
        self.tracks
            .iter()
            .map(|(role, track)| match (role, track.media) {
                (_, Some(Media::Sound(bytes))) => bytes as u32 * 8 / 20,
                (Role::ShareLight | Role::WebcamLight, Some(Media::Video(spec))) => spec.kbps,
                _ => 0,
            })
            .sum()
    }

    fn publish(&mut self, role: Role, now: Instant) {
        let reserved = match role {
            Role::ShareFull | Role::WebcamFull => self.reserved_kbps(),
            _ => 0,
        };
        let Some(track) = self.tracks.get_mut(&role) else {
            return;
        };
        let Some(media) = track.media else { return };
        let header = Header {
            user: self.settings.user,
            track: role.track(),
            source: track.source,
            sequence: track.sequence,
            sent_us: now_us(),
        };
        let elapsed = now.saturating_duration_since(track.origin).as_micros() as u64;
        let (time, data, interval) = match media {
            Media::Sound(bytes) => {
                let time = MediaTime::new(track.sequence * 960, Frequency::FORTY_EIGHT_KHZ);
                (time, picture::sound(header, bytes), SOUND_INTERVAL)
            }
            Media::Video(spec) => {
                let allowed = match self.estimate_kbps {
                    Some(estimate) if spec.adaptive => {
                        let left = (estimate * 85 / 100).saturating_sub(reserved);
                        spec.kbps.min(left).max(250)
                    }
                    _ => spec.kbps,
                };
                let steps = now.saturating_duration_since(track.started).as_millis()
                    / RAMP_STEP.as_millis();
                let allowed = match spec.ramp_from {
                    Some(from) => {
                        allowed.min((f64::from(from) * 1.5f64.powi(steps.min(20) as i32)) as u32)
                    }
                    None => allowed,
                };
                let average = allowed as usize * 125 / spec.fps as usize;
                let size = track.keyframe_due.then_some(spec.size);
                let bytes = if size.is_some() {
                    track.debt = average * (spec.keyframe_weight as usize - 1);
                    average * spec.keyframe_weight as usize
                } else {
                    // A key frame is paid back over a second.
                    let saved = track.debt.min(average * 3 / 5);
                    track.debt -= saved;
                    average - saved
                };
                let time = MediaTime::new(elapsed * 90_000 / 1_000_000, Frequency::NINETY_KHZ);
                let data = picture::picture(header, size, bytes);
                (time, data, Duration::from_secs(1) / spec.fps)
            }
        };
        track.next += interval;
        if track.next < now {
            track.next = now + interval;
        }
        let bytes = data.len() as u64;
        let mid = track.mid;
        if !self.write(mid, now, time, data) {
            return;
        }
        if let Some(track) = self.tracks.get_mut(&role) {
            track.sequence += 1;
            track.keyframe_due = false;
        }
        let mut log = self.log();
        *log.published.entry(role).or_default() += 1;
        *log.published_bytes.entry(role).or_default() += bytes;
    }

    fn write(&mut self, mid: Mid, now: Instant, time: MediaTime, data: Vec<u8>) -> bool {
        if !self.rtc.is_connected() {
            return false;
        }
        let Some(writer) = self.rtc.writer(mid) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        writer.write(pt, now, time, data).is_ok()
    }
}
