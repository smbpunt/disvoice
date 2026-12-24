//! str0m WebRTC session on the shared UDP port: what is common to the
//! `voice` and `screen` sessions (ICE-lite, announced candidate, sending of
//! datagrams, deadlines, closing). The content of each session is
//! decided by `peer` (voice) and `screen::peer` (screen).

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{ErrorCode, IceCandidateLine};
use str0m::config::CryptoProvider;
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig};

use super::demux::is_ice_check;
use super::outbox::Outbox;
use crate::announce::Announced;

/// ICE candidates accepted from a client per session: beyond that, a client
/// would endlessly grow the list of pairs to check.
const MAX_REMOTE_CANDIDATES: usize = 16;

/// Deadlines already passed handled in a row for a session; beyond that, it
/// goes on at the next turn of its task, after the others.
const MAX_PAST_DEADLINES: usize = 256;

/// Address announced to clients for the UDP port of the server.
#[derive(Debug, Clone)]
pub(crate) struct Endpoint {
    /// Local UDP port.
    port: u16,
    /// Listening address; if it is not "all interfaces",
    /// it is the one announced.
    bind_ip: IpAddr,
    /// Configured public address (NAT, Docker), kept up to date when
    /// it is a host name: announced first when it is known.
    announced: Announced,
}

impl Endpoint {
    /// Port listening on `local`, announced as `announced` if there is one.
    pub(crate) fn new(local: SocketAddr, announced: Announced) -> Self {
        Self {
            port: local.port(),
            bind_ip: local.ip(),
            announced,
        }
    }

    /// Candidate announced to a client who reaches the server through `local_ip`:
    /// the configured public address, otherwise the listening address, otherwise (listening
    /// on all interfaces) the one through which it reached us.
    pub(crate) fn candidate_for(&self, local_ip: IpAddr) -> SocketAddr {
        if let Some(announced) = *self.announced.borrow() {
            return announced;
        }
        let ip = if self.bind_ip.is_unspecified() {
            local_ip
        } else {
            self.bind_ip
        };
        SocketAddr::new(ip, self.port)
    }
}

/// str0m session of a participant, in ICE-lite, with a single candidate.
pub(crate) struct Link {
    rtc: Rtc,
    candidate: SocketAddr,
    deadline: Instant,
    /// Local ICE `ufrag`, which routes the first STUN packet of an address.
    ufrag: String,
    remote_candidates: usize,
}

impl Link {
    /// New session on this codec configuration, announcing
    /// `candidate`.
    pub(crate) fn open(
        config: RtcConfig,
        crypto: &Arc<CryptoProvider>,
        candidate: SocketAddr,
        now: Instant,
    ) -> Result<Self, ErrorCode> {
        let mut rtc = config
            .set_crypto_provider(Arc::clone(crypto))
            .set_ice_lite(true)
            .build(now);
        let host = Candidate::host(candidate, "udp").map_err(|error| {
            tracing::error!("ICE candidate {candidate} refused: {error}");
            ErrorCode::Internal
        })?;
        rtc.add_local_candidate(host);
        let ufrag = rtc.direct_api().local_ice_credentials().ufrag;
        Ok(Self {
            rtc,
            candidate,
            deadline: now,
            ufrag,
            remote_candidates: 0,
        })
    }

    /// str0m session, for negotiation and tracks.
    pub(crate) fn rtc(&mut self) -> &mut Rtc {
        &mut self.rtc
    }

    /// Current local ICE `ufrag`.
    pub(crate) fn ufrag(&self) -> &str {
        &self.ufrag
    }

    /// After a negotiation: the new local `ufrag` if an ICE restart
    /// changed it, so that routing follows.
    pub(crate) fn renewed_ufrag(&mut self) -> Option<String> {
        let current = self.rtc.direct_api().local_ice_credentials().ufrag;
        if current == self.ufrag {
            return None;
        }
        self.ufrag.clone_from(&current);
        Some(current)
    }

    /// Adds an ICE candidate of the client; `invalid_state` beyond
    /// `MAX_REMOTE_CANDIDATES`, `malformed_message` if it is unreadable.
    pub(crate) fn add_remote_candidate(
        &mut self,
        line: &IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        if self.remote_candidates >= MAX_REMOTE_CANDIDATES {
            return Err(ErrorCode::InvalidState);
        }
        let text = line.as_str();
        let text = text.strip_prefix("a=").unwrap_or(text);
        let candidate =
            Candidate::from_sdp_string(text).map_err(|_| ErrorCode::MalformedMessage)?;
        self.rtc.add_remote_candidate(candidate);
        self.remote_candidates += 1;
        Ok(())
    }

    /// Provides a datagram received at `at` from `source`; returns true if
    /// it is a STUN that the session accepts, integrity verified: the address
    /// can then be routed to it (`demux`).
    pub(crate) fn receive(&mut self, at: Instant, source: SocketAddr, data: &[u8]) -> bool {
        let Ok(receive) = Receive::new(Protocol::Udp, source, self.candidate, data) else {
            return false;
        };
        let input = Input::Receive(at, receive);
        let verified = is_ice_check(data) && self.rtc.accepts(&input);
        self.handle(input);
        verified
    }

    /// Advances the time of the session.
    pub(crate) fn timeout(&mut self, now: Instant) {
        self.handle(Input::Timeout(now));
    }

    fn handle(&mut self, input: Input) {
        if let Err(error) = self.rtc.handle_input(input) {
            tracing::debug!("WebRTC session closed: {error}");
            self.rtc.disconnect();
        }
    }

    /// Next deadline of the session.
    pub(crate) fn deadline(&self) -> Instant {
        self.deadline
    }

    /// Is the session still usable?
    pub(crate) fn is_alive(&self) -> bool {
        self.rtc.is_alive()
    }

    /// Drains the outputs of the session until the next deadline to come:
    /// sends its datagrams and passes its events to `on_event`. An
    /// ICE loss closes the session.
    ///
    /// str0m sends a written frame only once its time is advanced, and says
    /// so by a deadline already passed: it is handled here, a turn of the
    /// task per deadline would delay the packets.
    pub(crate) fn poll(&mut self, outbox: &mut Outbox, mut on_event: impl FnMut(Event)) {
        let mut catch_up = MAX_PAST_DEADLINES;
        while self.rtc.is_alive() {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(deadline)) => {
                    self.deadline = deadline;
                    let now = Instant::now();
                    if deadline > now || catch_up == 0 {
                        return;
                    }
                    catch_up -= 1;
                    self.timeout(now);
                }
                Ok(Output::Transmit(transmit)) => {
                    let data: Vec<u8> = transmit.contents.into();
                    outbox.send(transmit.destination, data, Instant::now());
                }
                Ok(Output::Event(Event::IceConnectionStateChange(
                    IceConnectionState::Disconnected,
                ))) => self.rtc.disconnect(),
                Ok(Output::Event(event)) => on_event(event),
                Err(error) => {
                    tracing::debug!("WebRTC session in error: {error}");
                    self.rtc.disconnect();
                }
            }
        }
    }

    /// Closes the session: the end (DTLS `close_notify`, RTCP BYE) goes out at the
    /// next `poll`.
    pub(crate) fn close(&mut self) {
        if self.rtc.close().is_err() {
            self.rtc.disconnect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::announce::fixed;

    #[test]
    fn announced_candidate_prefers_the_public_address() {
        let any: SocketAddr = "0.0.0.0:7444".parse().unwrap();
        let client_side: IpAddr = "192.168.1.10".parse().unwrap();
        assert_eq!(
            Endpoint::new(any, fixed(None)).candidate_for(client_side),
            "192.168.1.10:7444".parse().unwrap()
        );
        let bound: SocketAddr = "10.0.0.2:7444".parse().unwrap();
        assert_eq!(
            Endpoint::new(bound, fixed(None)).candidate_for(client_side),
            bound
        );
        let public: SocketAddr = "203.0.113.7:9000".parse().unwrap();
        assert_eq!(
            Endpoint::new(any, fixed(Some(public))).candidate_for(client_side),
            public
        );
    }

    #[test]
    fn candidate_follows_a_refreshed_public_address() {
        let any: SocketAddr = "0.0.0.0:7444".parse().unwrap();
        let client_side: IpAddr = "192.168.1.10".parse().unwrap();
        let (sender, announced) = tokio::sync::watch::channel(None);
        let endpoint = Endpoint::new(any, announced);
        assert_eq!(
            endpoint.candidate_for(client_side),
            "192.168.1.10:7444".parse().unwrap()
        );
        let public: SocketAddr = "198.51.100.9:7444".parse().unwrap();
        sender.send_replace(Some(public));
        assert_eq!(endpoint.candidate_for(client_side), public);
    }
}
