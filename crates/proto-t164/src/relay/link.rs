//! str0m session on the shared port: `voice/link.rs` of the server, with the
//! refused sends counted and the view mark negotiated.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{H264_PAYLOAD_TYPE, H264_PROFILE_LEVEL_ID, H264_RTX_PAYLOAD_TYPE};
use str0m::bwe::Bitrate;
use str0m::change::SdpOffer;
use str0m::config::CryptoProvider;
use str0m::media::Pt;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;

use super::RelaySettings;
use super::demux::{RouteChange, RouteKey, is_ice_check};
use super::meter::Meter;
use super::outbox::Outbox;
use crate::mark::{MARK_ID, mark_extension};

/// What it takes to open sessions.
#[derive(Clone)]
pub(super) struct Opener {
    pub(super) crypto: Arc<CryptoProvider>,
    pub(super) candidate: SocketAddr,
    pub(super) routes: mpsc::UnboundedSender<RouteChange>,
    pub(super) settings: Arc<RelaySettings>,
}

pub(super) struct Link {
    pub(super) rtc: Rtc,
    candidate: SocketAddr,
    pub(super) deadline: Instant,
    key: RouteKey,
    routes: mpsc::UnboundedSender<RouteChange>,
    loose: bool,
}

impl Opener {
    /// New session; `video`: H.264, and the estimate if it is on.
    pub(super) fn open(&self, key: RouteKey, video: bool, now: Instant) -> Result<Link, String> {
        let mut config = Rtc::builder()
            .set_crypto_provider(Arc::clone(&self.crypto))
            .set_ice_lite(true)
            .clear_codecs()
            .enable_opus(true, false);
        if video {
            config.codec_config().add_h264(
                Pt::from(H264_PAYLOAD_TYPE),
                Some(Pt::from(H264_RTX_PAYLOAD_TYPE)),
                true,
                H264_PROFILE_LEVEL_ID,
            );
            if !self.settings.no_marks {
                config = config.set_extension(MARK_ID, mark_extension());
            }
            if let Some(kbps) = self.settings.first_estimate {
                config = config
                    .enable_bwe(Some(Bitrate::kbps(u64::from(kbps))))
                    .set_bwe_smoothing(!self.settings.raw_estimate);
            }
        }
        let mut rtc = config.build(now);
        let host = Candidate::host(self.candidate, "udp").map_err(|error| error.to_string())?;
        rtc.add_local_candidate(host);
        let ufrag = rtc.direct_api().local_ice_credentials().ufrag;
        let _ = self.routes.send(RouteChange::Register(ufrag, key));
        Ok(Link {
            rtc,
            candidate: self.candidate,
            deadline: now,
            key,
            routes: self.routes.clone(),
            loose: self.settings.loose_poll,
        })
    }
}

impl Link {
    pub(super) fn accept_offer(&mut self, sdp: &str) -> Result<String, String> {
        let offer = SdpOffer::from_sdp_string(sdp).map_err(|error| error.to_string())?;
        let answer = self.rtc.sdp_api().accept_offer(offer);
        Ok(answer.map_err(|error| error.to_string())?.to_sdp_string())
    }

    pub(super) fn receive(&mut self, at: Instant, source: SocketAddr, data: &[u8]) {
        let Ok(receive) = Receive::new(Protocol::Udp, source, self.candidate, data) else {
            return;
        };
        let input = Input::Receive(at, receive);
        if is_ice_check(data) && self.rtc.accepts(&input) {
            let _ = self.routes.send(RouteChange::Learn(source, self.key));
        }
        self.handle(input);
    }

    pub(super) fn timeout(&mut self, now: Instant) {
        self.handle(Input::Timeout(now));
    }

    fn handle(&mut self, input: Input) {
        if self.rtc.handle_input(input).is_err() {
            self.rtc.disconnect();
        }
    }

    pub(super) fn poll(
        &mut self,
        socket: &UdpSocket,
        outbox: &mut Outbox,
        meter: &mut Meter,
        mut on_event: impl FnMut(Event),
    ) {
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => {
                    self.deadline = deadline;
                    let now = Instant::now();
                    if self.loose || deadline > now {
                        return;
                    }
                    self.timeout(now);
                }
                Ok(Output::Transmit(transmit)) => {
                    let data: Vec<u8> = transmit.contents.into();
                    outbox.send(socket, meter, transmit.destination, data);
                }
                Ok(Output::Event(Event::IceConnectionStateChange(
                    IceConnectionState::Disconnected,
                ))) => self.rtc.disconnect(),
                Ok(Output::Event(event)) => on_event(event),
                Err(_) => self.rtc.disconnect(),
            }
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.routes.send(RouteChange::Forget(self.key));
    }
}
