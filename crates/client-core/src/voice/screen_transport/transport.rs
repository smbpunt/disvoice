//! `screen` session task: str0m `Rtc`, UDP socket, tracks and routes
//! of the outgoing ([`sending`]) and watched shares.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE, TrackRole, VideoSlot,
};
use str0m::bwe::{Bitrate, BweKind};
use str0m::change::SdpPendingOffer;
use str0m::media::{KeyframeRequestKind, MediaData, Pt};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};

use super::tracks::Negotiation;
use super::uplink::Uplink;
use super::{Media, Order, ReceivedVideo, SenderSignals, ViewerRoutes};
use crate::media::share::{FrameVerdict, WatchGate};
use crate::voice::{IncomingFrame, VoiceError};

mod offers;
mod sending;

/// UDP receive buffer size.
const DATAGRAM_BUFFER: usize = 2048;

/// Maximum wait with no deadline.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Deadlines already passed handled in a row; beyond that, the loop first
/// looks at what it receives.
const MAX_PAST_DEADLINES: usize = 256;

/// Starting estimate of the upstream bandwidth: that of the peak
/// bitrate at 30 frames per second; the estimate then corrects it.
const INITIAL_ESTIMATE_KBPS: u64 = 6_000;

/// Video RTP clock, in ticks per second.
const VIDEO_CLOCK: u64 = 90_000;

/// Session task: `Rtc`, socket, tracks and routes.
pub(super) struct Transport {
    rtc: Rtc,
    socket: UdpSocket,
    local: SocketAddr,
    /// Offer awaiting an answer; dropping it cancels it (str0m changes
    /// nothing in the session before the answer).
    pending: Option<SdpPendingOffer>,
    negotiation: Negotiation,
    sender: Option<Arc<SenderSignals>>,
    uplink: Uplink,
    viewer: Option<ViewerRoutes>,
    gate: Option<WatchGate>,
    connected: watch::Sender<bool>,
}

impl Transport {
    pub(super) fn new(
        socket: UdpSocket,
        connected: watch::Sender<bool>,
    ) -> Result<Self, VoiceError> {
        let local = socket.local_addr()?;
        let mut config = Rtc::builder()
            .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
            .clear_codecs()
            .enable_bwe(Some(Bitrate::kbps(INITIAL_ESTIMATE_KBPS)));
        config.codec_config().add_h264(
            Pt::from(H264_PAYLOAD_TYPE),
            Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
            true,
            H264_PROFILE_LEVEL_ID,
        );
        let mut rtc = config.enable_opus(true, false).build(Instant::now());
        let candidate =
            Candidate::host(local, "udp").map_err(|error| VoiceError::Rtc(error.to_string()))?;
        rtc.add_local_candidate(candidate);
        Ok(Self {
            rtc,
            socket,
            local,
            pending: None,
            negotiation: Negotiation::default(),
            sender: None,
            uplink: Uplink::default(),
            viewer: None,
            gate: None,
            connected,
        })
    }

    pub(super) async fn run(
        mut self,
        mut orders: mpsc::Receiver<Order>,
        mut media: mpsc::Receiver<Media>,
    ) {
        let mut buffer = vec![0u8; DATAGRAM_BUFFER];
        while self.rtc.is_alive() {
            self.probe_if_due(Instant::now());
            let deadline = self.poll();
            tokio::select! {
                received = self.socket.recv_from(&mut buffer) => match received {
                    Ok((length, source)) => self.receive(source, &buffer[..length]),
                    Err(error) => tracing::debug!("UDP receive (screen): {error}"),
                },
                order = orders.recv() => match order {
                    Some(Order::Close) | None => {
                        if self.rtc.close().is_err() {
                            self.rtc.disconnect();
                        }
                        // Lets the end of the session go out (DTLS).
                        self.poll();
                        break;
                    }
                    Some(order) => self.execute(order),
                },
                Some(media) = media.recv() => self.send(media),
                () = tokio::time::sleep_until(deadline.into()) => {
                    self.handle(Input::Timeout(Instant::now()));
                }
            }
        }
        self.set_connected(false);
    }

    fn execute(&mut self, order: Order) {
        match order {
            Order::Answer(sdp, reply) => {
                let _ = reply.send(self.accept_answer(&sdp));
            }
            Order::Want(tracks, reply) => {
                let _ = reply.send(self.want(&tracks));
            }
            Order::Refused(reply) => {
                let _ = reply.send(self.refuse());
            }
            Order::Sender(signals) => self.plug_sender(signals),
            Order::Desire(kbps) => self.desire(kbps, Instant::now()),
            Order::Viewer(routes) => self.viewer = routes,
            Order::Watch(sharer) => {
                // What is already waiting in the socket comes from the previous share:
                // read now, before changing port, so as not to be
                // taken for the new one (the task may have fallen behind).
                self.drain();
                self.gate = sharer.map(WatchGate::new);
            }
            Order::DecodeFailed => {
                if let Some(gate) = &mut self.gate
                    && gate.lost(Instant::now())
                {
                    self.request_keyframe();
                }
            }
            // Handled by the loop.
            Order::Close => {}
        }
    }

    /// Handles all datagrams already received, without waiting.
    fn drain(&mut self) {
        let mut buffer = [0u8; DATAGRAM_BUFFER];
        while let Ok((length, source)) = self.socket.try_recv_from(&mut buffer) {
            self.receive(source, &buffer[..length]);
        }
    }

    fn receive(&mut self, source: SocketAddr, data: &[u8]) {
        if let Ok(receive) = Receive::new(Protocol::Udp, source, self.local, data) {
            self.handle(Input::Receive(Instant::now(), receive));
        }
    }

    fn handle(&mut self, input: Input) {
        if let Err(error) = self.rtc.handle_input(input) {
            tracing::warn!("\"screen\" session closed: {error}");
            self.rtc.disconnect();
        }
    }

    /// Drains the session outputs; returns the next deadline to come.
    ///
    /// The estimate makes str0m space its packets out: it asks for one turn
    /// per packet, by a deadline already passed. It is handled here: a trip
    /// through the task for each would delay the pictures until they are
    /// lost.
    fn poll(&mut self) -> Instant {
        let mut catch_up = MAX_PAST_DEADLINES;
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => {
                    let now = Instant::now();
                    if deadline > now || catch_up == 0 {
                        let probe = self.uplink.deadline();
                        return probe.map_or(deadline, |probe| probe.min(deadline));
                    }
                    catch_up -= 1;
                    self.handle(Input::Timeout(now));
                }
                Ok(Output::Transmit(transmit)) => {
                    // UDP: a datagram lost for lack of room is acceptable.
                    let _ = self
                        .socket
                        .try_send_to(&transmit.contents, transmit.destination);
                }
                Ok(Output::Event(event)) => self.on_event(event),
                Err(error) => {
                    tracing::warn!("\"screen\" session error: {error}");
                    self.rtc.disconnect();
                }
            }
        }
        Instant::now() + IDLE_WAKEUP
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Connected => self.set_connected(true),
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                self.rtc.disconnect();
            }
            Event::KeyframeRequest(request) => self.keyframe_asked(request.mid),
            Event::EgressBitrateEstimate(
                BweKind::Twcc { estimate, .. } | BweKind::Remb { estimate, .. },
            ) => self.estimated(estimate),
            Event::MediaData(data) => self.on_media(data),
            // Statistics, announced tracks...: nothing to do here.
            _ => {}
        }
    }

    fn on_media(&mut self, data: MediaData) {
        match self.negotiation.lines().role(data.mid) {
            Some(TrackRole::ViewAudio { .. }) => self.on_sound(data),
            Some(TrackRole::View { .. }) => self.on_picture(data),
            // Sent, never received.
            Some(
                TrackRole::ShareFull
                | TrackRole::ShareLight
                | TrackRole::ShareAudio
                | TrackRole::WebcamFull
                | TrackRole::WebcamLight,
            )
            | None => {}
        }
    }

    fn on_sound(&mut self, data: MediaData) {
        let (Some(gate), Some(routes)) = (&self.gate, &self.viewer) else {
            return;
        };
        // Nothing before the sharer's first key frame: a frame
        // still on its way from the previous share would take its name.
        if !gate.audio_allowed() {
            return;
        }
        let frame = IncomingFrame {
            user_id: gate.sharer(),
            rtp_time: data.time.numer(),
            payload: data.data,
        };
        // Audio engine late: the frame is lost.
        let _ = routes.audio.try_send(frame);
    }

    fn on_picture(&mut self, data: MediaData) {
        let (Some(gate), Some(routes)) = (&mut self.gate, &self.viewer) else {
            return;
        };
        let now = Instant::now();
        let request = match gate.on_frame(data.contiguous, data.is_keyframe(), now) {
            FrameVerdict::Decode => {
                let video = ReceivedVideo {
                    timestamp: Duration::from_micros(data.time.numer() * 1_000_000 / VIDEO_CLOCK),
                    data: data.data,
                };
                routes.video.try_send(video).is_err() && gate.lost(now)
            }
            FrameVerdict::Skip => false,
            FrameVerdict::SkipAndRequest => true,
        };
        if request {
            self.request_keyframe();
        }
    }

    /// Requests a key frame from the server (PLI) on the received video track.
    fn request_keyframe(&mut self) {
        let view = TrackRole::View {
            slot: VideoSlot::FIRST,
        };
        let Some(mid) = self.negotiation.lines().mid(view) else {
            return;
        };
        if let Some(mut writer) = self.rtc.writer(mid)
            && let Err(error) = writer.request_keyframe(None, KeyframeRequestKind::Pli)
        {
            tracing::debug!("key frame request impossible: {error}");
        }
    }

    fn set_connected(&mut self, connected: bool) {
        self.connected.send_replace(connected);
        self.publish_sender_state();
    }
}

#[cfg(test)]
mod tests;
