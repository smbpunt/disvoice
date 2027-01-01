//! `screen` session task: str0m `Rtc`, UDP socket, tracks and routes
//! of the outgoing ([`mod@sending`]) and watched videos ([`receiving`]).

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE};
use str0m::bwe::{Bitrate, BweKind};
use str0m::change::SdpPendingOffer;
use str0m::media::Pt;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};

use super::mark::with_marks;
use super::reception::Receptions;
use super::tracks::Negotiation;
use super::uplink::Uplink;
use super::{Media, Order};
use crate::inbox::let_go;
use crate::media::Demand;
use crate::voice::VoiceError;

mod offers;
mod receiving;
mod sending;

use sending::Senders;

/// UDP receive buffer size.
const DATAGRAM_BUFFER: usize = 2048;

/// Datagrams read in a row at most, before the outputs of the session and the
/// orders: several videos arrive in bursts, and one turn of the loop for each
/// datagram costs more than handling it.
const READ_BATCH: usize = 64;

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
    senders: Senders,
    demand: Demand,
    uplink: Uplink,
    receptions: Receptions,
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
        let config = with_marks(config.enable_opus(true, false));
        let mut rtc = config.build(Instant::now());
        let candidate =
            Candidate::host(local, "udp").map_err(|error| VoiceError::Rtc(error.to_string()))?;
        rtc.add_local_candidate(candidate);
        Ok(Self {
            rtc,
            socket,
            local,
            pending: None,
            negotiation: Negotiation::default(),
            senders: Senders::default(),
            demand: Demand::default(),
            uplink: Uplink::default(),
            receptions: Receptions::default(),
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
                    Ok((length, source)) => {
                        self.receive(source, &buffer[..length]);
                        self.read_waiting(&mut buffer);
                    }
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
        let_go(orders).await;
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
            Order::Sender(kind, signals) => self.plug_sender(kind, signals),
            Order::Desire(demand) => self.desire(demand, Instant::now()),
            Order::Receive(views) => self.receptions.follow(&views),
            Order::Decoder(view, routes) => {
                if self.receptions.plug(view, routes, Instant::now()) {
                    self.request_keyframe(view.0);
                }
            }
            Order::DecodeFailed(view) => {
                if self.receptions.decode_failed(view, Instant::now()) {
                    self.request_keyframe(view.0);
                }
            }
            // Handled by the loop.
            Order::Close => {}
        }
    }

    /// Handles the datagrams already received, without waiting, up to
    /// [`READ_BATCH`].
    fn read_waiting(&mut self, buffer: &mut [u8]) {
        for _ in 0..READ_BATCH {
            let Ok((length, source)) = self.socket.try_recv_from(buffer) else {
                return;
            };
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

    fn set_connected(&mut self, connected: bool) {
        self.connected.send_replace(connected);
        self.publish_sender_state();
    }
}

#[cfg(test)]
mod tests;
