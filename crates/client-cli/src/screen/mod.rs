//! Synthetic sharer and viewer of the `screen` session (load test, F117,
//! F120): one str0m client per session, on its own UDP socket, in its own
//! task. Configured like the Disvoice client: H.264 108 (profile `42e01f`)
//! and its RTX 109, Opus.
//!
//! - The sharer sends fake H.264 pictures at the requested bitrate
//!   (keyframe at the start and at each server request, three times
//!   bigger) and the share audio (fake Opus at 128 kbit/s).
//! - The viewer offers a receive-only video track and audio track and
//!   counts what it receives (`ViewerReport`).

mod report;

use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

use anyhow::Context;
use disvoice_protocol::{
    ClientMessage, H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, MediaId,
    OfferSession, OfferedTrack, OfferedTracks, SessionDescription, TrackRole, UserId, VideoSlot,
};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{Direction, Frequency, MediaData, MediaKind, MediaTime, Mid, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

pub(crate) use report::{ScreenReport, SharerReport, ViewerReport};

use crate::synthetic::{self, Header};

/// A keyframe weighs as much as three ordinary pictures.
const KEYFRAME_FACTOR: usize = 3;

/// Share audio: stereo Opus at 128 kbit/s, 20 ms frames.
const SHARE_AUDIO_BYTES: usize = 128_000 / 8 / 50;

/// Size of the UDP receive buffer.
const DATAGRAM_BUFFER: usize = 2048;

/// Maximum wait without a deadline.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Role of a synthetic `screen` session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreenRole {
    /// Shares at `kbps`, `fps` pictures per second, with audio.
    Sharer { user: UserId, kbps: u32, fps: u32 },
    /// Watches a share.
    Viewer,
}

impl ScreenRole {
    /// Direction of its lines, and what its video and its audio carry.
    fn tracks(self) -> (Direction, TrackRole, TrackRole) {
        let slot = VideoSlot::FIRST;
        match self {
            ScreenRole::Sharer { .. } => (
                Direction::SendOnly,
                TrackRole::ShareFull,
                TrackRole::ShareAudio,
            ),
            ScreenRole::Viewer => (
                Direction::RecvOnly,
                TrackRole::View { slot },
                TrackRole::ViewAudio { slot },
            ),
        }
    }
}

/// Synthetic `screen` session, in its task.
pub(crate) struct ScreenLink {
    answers: mpsc::Sender<String>,
    connected: watch::Receiver<bool>,
    task: JoinHandle<ScreenReport>,
}

impl ScreenLink {
    /// Prepares the session on `local_ip` (local address towards the
    /// server); returns the `sdp_offer` offer to send.
    pub(crate) async fn start(
        local_ip: IpAddr,
        role: ScreenRole,
    ) -> anyhow::Result<(Self, ClientMessage)> {
        let (connected_tx, connected) = watch::channel(false);
        let (session, offer) = Session::new(local_ip, role, connected_tx).await?;
        let (answers, inbox) = mpsc::channel(4);
        let tracks = session.offered_tracks()?;
        let task = tokio::spawn(session.run(inbox));
        let offer = ClientMessage::SdpOffer {
            session: OfferSession::Screen { tracks },
            sdp: SessionDescription::new(offer).context("« screen » offer too long")?,
        };
        let link = Self {
            answers,
            connected,
            task,
        };
        Ok((link, offer))
    }

    /// Server answer to the offer.
    pub(crate) async fn answer(&self, sdp: &SessionDescription) -> anyhow::Result<()> {
        self.answers
            .send(sdp.as_str().to_owned())
            .await
            .context("« screen » session closed")
    }

    /// Tracks the establishment of the session (ICE and DTLS).
    pub(crate) fn connected(&self) -> watch::Receiver<bool> {
        self.connected.clone()
    }

    /// Closes the session; returns its result.
    pub(crate) async fn finish(self) -> anyhow::Result<ScreenReport> {
        drop(self.answers);
        self.task.await.context("« screen » session interrupted")
    }
}

/// str0m session and its counts.
struct Session {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    pending: Option<SdpPendingOffer>,
    role: ScreenRole,
    video: Mid,
    audio: Mid,
    connected: watch::Sender<bool>,
    opened: Instant,
    wants_keyframe: bool,
    video_sequence: u64,
    audio_sequence: u64,
    sharer: SharerReport,
    viewer: ViewerReport,
}

impl Session {
    async fn new(
        local_ip: IpAddr,
        role: ScreenRole,
        connected: watch::Sender<bool>,
    ) -> anyhow::Result<(Self, String)> {
        let socket = UdpSocket::bind((local_ip, 0)).await?;
        let local = socket.local_addr()?;
        let mut config = Rtc::builder().clear_codecs();
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
            true,
            H264_PROFILE_LEVEL_ID,
        );
        let opened = Instant::now();
        let mut rtc = config.enable_opus(true, false).build(opened);
        rtc.add_local_candidate(Candidate::host(local, "udp")?);
        let (direction, ..) = role.tracks();
        let mut changes = rtc.sdp_api();
        let video = changes.add_media(MediaKind::Video, direction, None, None, None);
        let audio = changes.add_media(MediaKind::Audio, direction, None, None, None);
        let (offer, pending) = changes.apply().context("empty « screen » offer")?;
        let session = Self {
            rtc,
            socket,
            local,
            pending: Some(pending),
            role,
            video,
            audio,
            connected,
            opened,
            wants_keyframe: true,
            video_sequence: 0,
            audio_sequence: 0,
            sharer: SharerReport::default(),
            viewer: ViewerReport::default(),
        };
        Ok((session, offer.to_sdp_string()))
    }

    /// Role of the two lines of the offer.
    fn offered_tracks(&self) -> anyhow::Result<OfferedTracks> {
        let (_, video, audio) = self.role.tracks();
        let track = |mid: Mid, role| {
            let mid = MediaId::new(mid.to_string())?;
            anyhow::Ok(OfferedTrack { mid, role })
        };
        let tracks = vec![track(self.video, video)?, track(self.audio, audio)?];
        Ok(OfferedTracks::new(tracks)?)
    }

    async fn run(mut self, mut answers: mpsc::Receiver<String>) -> ScreenReport {
        let mut buffer = vec![0u8; DATAGRAM_BUFFER];
        let fps = match self.role {
            ScreenRole::Sharer { fps, .. } => fps.max(1),
            ScreenRole::Viewer => 1,
        };
        let sharing = matches!(self.role, ScreenRole::Sharer { .. });
        let mut video_tick = tokio::time::interval(Duration::from_secs(1) / fps);
        // A late sharer does not catch up in a burst: like an encoder.
        video_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut audio_tick = tokio::time::interval(Duration::from_millis(20));
        while self.rtc.is_alive() {
            let deadline = self.poll();
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => {
                    if let Ok((length, source)) = received {
                        self.receive(source, &buffer[..length]);
                    }
                }
                answer = answers.recv() => match answer {
                    Some(sdp) => self.accept_answer(&sdp),
                    None => {
                        if self.rtc.close().is_err() {
                            self.rtc.disconnect();
                        }
                        self.poll();
                        break;
                    }
                },
                _ = video_tick.tick(), if sharing => self.send_video(),
                _ = audio_tick.tick(), if sharing => self.send_audio(),
                () = tokio::time::sleep_until(deadline.into()) => {
                    self.handle(Input::Timeout(Instant::now()));
                }
            }
        }
        let _ = self.connected.send(false);
        match self.role {
            ScreenRole::Sharer { .. } => ScreenReport::Sharer(self.sharer),
            ScreenRole::Viewer => ScreenReport::Viewer(self.viewer),
        }
    }

    fn accept_answer(&mut self, sdp: &str) {
        let accepted = SdpAnswer::from_sdp_string(sdp).ok().and_then(|answer| {
            let pending = self.pending.take()?;
            self.rtc.sdp_api().accept_answer(pending, answer).ok()
        });
        if accepted.is_none() {
            // Unreadable answer: the session will not establish, which the
            // orchestrator will see (client never ready, no picture).
            self.rtc.disconnect();
        }
    }

    fn receive(&mut self, source: SocketAddr, data: &[u8]) {
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, data) {
            self.handle(Input::Receive(Instant::now(), receive));
        }
    }

    fn handle(&mut self, input: Input) {
        if self.rtc.handle_input(input).is_err() {
            self.rtc.disconnect();
        }
    }

    /// Drains the session outputs; returns the next deadline.
    fn poll(&mut self) -> Instant {
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => return deadline,
                Ok(Output::Transmit(transmit)) => {
                    // UDP: a datagram dropped for lack of room is acceptable.
                    let _ = self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination);
                }
                Ok(Output::Event(event)) => self.on_event(event),
                Err(_) => self.rtc.disconnect(),
            }
        }
        Instant::now() + IDLE_WAKEUP
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Connected => {
                let _ = self.connected.send(true);
            }
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                self.rtc.disconnect();
            }
            Event::KeyframeRequest(request) if request.mid == self.video => {
                self.wants_keyframe = true;
                self.sharer.keyframe_requests += 1;
            }
            Event::MediaData(data) => self.on_media(&data),
            _ => {}
        }
    }

    fn on_media(&mut self, data: &MediaData) {
        if data.mid == self.video {
            let now_us = synthetic::now_us();
            self.viewer
                .record_video(&data.data, self.opened, Instant::now(), now_us);
        } else if data.mid == self.audio {
            self.viewer.audio_frames += 1;
        }
    }

    fn send_video(&mut self) {
        let ScreenRole::Sharer { user, kbps, fps } = self.role else {
            return;
        };
        if !*self.connected.borrow() {
            return;
        }
        let keyframe = self.wants_keyframe;
        let plain = usize::try_from(kbps * 1000 / 8 / fps.max(1)).unwrap_or(usize::MAX);
        let size = if keyframe {
            plain.saturating_mul(KEYFRAME_FACTOR)
        } else {
            plain
        };
        let header = Header {
            sender: user.get(),
            sequence: self.video_sequence,
            sent_at_us: synthetic::now_us(),
        };
        let payload = synthetic::encode_video(header, keyframe, size);
        let ticks = 90_000 / u64::from(fps.max(1));
        let time = MediaTime::new(self.video_sequence * ticks, Frequency::NINETY_KHZ);
        if self.write(self.video, time, payload) {
            self.wants_keyframe = false;
            self.video_sequence += 1;
            self.sharer.frames += 1;
            self.sharer.keyframes += u64::from(keyframe);
            self.sharer.bytes += size as u64;
        }
    }

    fn send_audio(&mut self) {
        let ScreenRole::Sharer { user, .. } = self.role else {
            return;
        };
        if !*self.connected.borrow() {
            return;
        }
        let header = Header {
            sender: user.get(),
            sequence: self.audio_sequence,
            sent_at_us: synthetic::now_us(),
        };
        let payload = synthetic::encode(header, SHARE_AUDIO_BYTES);
        let time = MediaTime::new(self.audio_sequence * 960, Frequency::FORTY_EIGHT_KHZ);
        if self.write(self.audio, time, payload) {
            self.audio_sequence += 1;
        }
    }

    fn write(&mut self, mid: Mid, time: MediaTime, payload: Vec<u8>) -> bool {
        let Some(writer) = self.rtc.writer(mid) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        writer.write(pt, Instant::now(), time, payload).is_ok()
    }
}
