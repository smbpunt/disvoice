//! Demultiplexing of UDP datagrams between WebRTC sessions, by
//! (user, session): pure logic. A STUN packet carries, in its
//! USERNAME attribute, the server's ICE `ufrag` ("server:client"), which
//! designates the session; it is handed over as is. The source address is
//! retained (for DTLS, SRTP and SRTCP) only once the session has verified
//! the STUN integrity (MESSAGE-INTEGRITY, ICE password) and said so
//! (`RouteChange::Learn`): a `ufrag` alone, which travels in clear, hijacks
//! nothing.
//!
//! An address already retained for a session is never given to
//! another as long as the first is open, and each session retains at
//! most `MAX_ADDRESSES_PER_SESSION` addresses (the least recently verified
//! is forgotten): the table stays bounded by the number of sessions.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::Instant;

use disvoice_protocol::{MediaSession, UserId};

/// Maximum addresses retained per session: as many as ICE candidates
/// accepted from a client (`link`), so that the address in use is
/// never evicted by the verifications of the others.
const MAX_ADDRESSES_PER_SESSION: usize = 16;

/// Destination WebRTC session: that of a user, voice or screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RouteKey {
    /// User.
    pub(crate) user: UserId,
    /// Voice session or screen share session.
    pub(crate) session: MediaSession,
}

/// Change of the routing table, requested by the task that owns
/// the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RouteChange {
    /// A session opens (or renewed its ICE credentials): its
    /// STUN packets carry this `ufrag`.
    Register(String, RouteKey),
    /// The session received from this address a STUN whose integrity it verified:
    /// what comes from it goes back to it.
    Learn(SocketAddr, RouteKey),
    /// A session is closed: its `ufrag` and its addresses are forgotten.
    Forget(RouteKey),
}

/// Datagram received, handed to the task of its session.
#[derive(Debug)]
pub(crate) struct Datagram {
    /// User whose session is the destination.
    pub(crate) user: UserId,
    /// Instant of reception.
    pub(crate) at: Instant,
    /// Source address.
    pub(crate) source: SocketAddr,
    /// Content.
    pub(crate) data: Vec<u8>,
}

/// Routing table of the receive loop.
#[derive(Debug, Default)]
pub(crate) struct Demux {
    ufrags: HashMap<String, RouteKey>,
    known: HashMap<SocketAddr, RouteKey>,
    /// Addresses retained for each session, from oldest to
    /// newest.
    addresses: HashMap<RouteKey, VecDeque<SocketAddr>>,
}

impl Demux {
    /// Applies a change of the table.
    pub(crate) fn apply(&mut self, change: RouteChange) {
        match change {
            RouteChange::Register(ufrag, key) => {
                self.ufrags.retain(|_, known| *known != key);
                self.ufrags.insert(ufrag, key);
            }
            RouteChange::Learn(source, key) => self.learn(source, key),
            RouteChange::Forget(key) => {
                self.ufrags.retain(|_, known| *known != key);
                if let Some(addresses) = self.addresses.remove(&key) {
                    for address in addresses {
                        self.known.remove(&address);
                    }
                }
            }
        }
    }

    /// Retains `source` for `key`, unless another session holds it;
    /// an address already retained becomes the most recent again.
    fn learn(&mut self, source: SocketAddr, key: RouteKey) {
        match self.known.get(&source) {
            Some(owner) if *owner != key => return,
            Some(_) => {
                if let Some(addresses) = self.addresses.get_mut(&key) {
                    addresses.retain(|address| *address != source);
                }
            }
            None => {}
        }
        let addresses = self.addresses.entry(key).or_default();
        addresses.push_back(source);
        self.known.insert(source, key);
        if addresses.len() > MAX_ADDRESSES_PER_SESSION
            && let Some(oldest) = addresses.pop_front()
        {
            self.known.remove(&oldest);
        }
    }

    /// Destination session of a datagram coming from `source`: through the
    /// `ufrag` of a STUN packet, otherwise through the address already retained.
    pub(crate) fn route(&self, source: SocketAddr, data: &[u8]) -> Option<RouteKey> {
        stun_server_ufrag(data)
            .and_then(|ufrag| self.ufrags.get(ufrag).copied())
            .or_else(|| self.known.get(&source).copied())
    }
}

/// Is the datagram a STUN message with a USERNAME (an ICE
/// check)?
pub(crate) fn is_ice_check(data: &[u8]) -> bool {
    stun_server_ufrag(data).is_some()
}

/// Magic cookie of a STUN message (RFC 5389).
const STUN_MAGIC: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];

/// USERNAME attribute.
const STUN_USERNAME: u16 = 0x0006;

/// Server `ufrag` in a STUN message (USERNAME = "server:client");
/// `None` if the datagram is not STUN or has no USERNAME.
pub(crate) fn stun_server_ufrag(data: &[u8]) -> Option<&str> {
    let header = data.get(..20)?;
    if header[0] & 0xC0 != 0 || header[4..8] != STUN_MAGIC {
        return None;
    }
    let mut position = 20;
    while let Some(attribute) = data.get(position..position + 4) {
        let kind = u16::from_be_bytes([attribute[0], attribute[1]]);
        let length = usize::from(u16::from_be_bytes([attribute[2], attribute[3]]));
        let value = data.get(position + 4..position + 4 + length)?;
        if kind == STUN_USERNAME {
            return std::str::from_utf8(value).ok()?.split(':').next();
        }
        // Attributes are aligned on 4 bytes.
        position += 4 + length.div_ceil(4) * 4;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    fn key(user: u64, session: MediaSession) -> RouteKey {
        RouteKey {
            user: UserId::new(user).unwrap(),
            session,
        }
    }

    /// Minimal STUN request with a USERNAME attribute (preceded by another
    /// attribute of unaligned length).
    fn stun(username: &str) -> Vec<u8> {
        let mut attributes = Vec::new();
        attributes.extend_from_slice(&[0x80, 0x22, 0x00, 0x03, b'a', b'b', b'c', 0]);
        attributes.extend_from_slice(&STUN_USERNAME.to_be_bytes());
        let length = u16::try_from(username.len()).unwrap();
        attributes.extend_from_slice(&length.to_be_bytes());
        attributes.extend_from_slice(username.as_bytes());
        attributes.resize(attributes.len().div_ceil(4) * 4, 0);
        let mut message = vec![0x00, 0x01];
        message.extend_from_slice(&u16::try_from(attributes.len()).unwrap().to_be_bytes());
        message.extend_from_slice(&STUN_MAGIC);
        message.extend_from_slice(&[7; 12]);
        message.extend_from_slice(&attributes);
        message
    }

    #[test]
    fn stun_username_gives_the_server_ufrag() {
        assert_eq!(stun_server_ufrag(&stun("srv1:cli")), Some("srv1"));
        assert_eq!(stun_server_ufrag(b"pas du stun"), None);
        // DTLS (first byte 20 to 63) or RTP (128 to 191): not STUN.
        let mut rtp = stun("srv1:cli");
        rtp[0] = 0x80;
        assert_eq!(stun_server_ufrag(&rtp), None);
        // Truncated attribute: nothing rather than an out-of-bounds read.
        let full = stun("srv1:cli");
        assert_eq!(stun_server_ufrag(&full[..full.len() - 6]), None);
    }

    #[test]
    fn stun_routes_by_session_and_verified_addresses_are_remembered() {
        let mut demux = Demux::default();
        let voice = key(1, MediaSession::Voice);
        let screen = key(1, MediaSession::Screen);
        demux.apply(RouteChange::Register("voix".into(), voice));
        demux.apply(RouteChange::Register("ecran".into(), screen));
        assert_eq!(demux.route(addr(1), b"dtls avant stun"), None);
        assert_eq!(demux.route(addr(1), &stun("voix:a")), Some(voice));
        assert_eq!(demux.route(addr(2), &stun("ecran:b")), Some(screen));
        // The `ufrag` alone does not cause anything to be retained.
        assert_eq!(demux.route(addr(1), b"srtp"), None);
        // Integrity verified by the session: DTLS and SRTP follow the address.
        demux.apply(RouteChange::Learn(addr(1), voice));
        demux.apply(RouteChange::Learn(addr(2), screen));
        assert_eq!(demux.route(addr(1), b"srtp"), Some(voice));
        assert_eq!(demux.route(addr(2), b"srtp"), Some(screen));
        assert_eq!(demux.route(addr(3), &stun("inconnu:c")), None);
    }

    /// A member who sends STUN with their own `ufrag` from a
    /// spoofed address does not hijack the victim's datagrams.
    #[test]
    fn an_address_is_never_taken_from_another_session() {
        let mut demux = Demux::default();
        let victim = key(1, MediaSession::Voice);
        let thief = key(2, MediaSession::Screen);
        demux.apply(RouteChange::Register("victime".into(), victim));
        demux.apply(RouteChange::Register("voleur".into(), thief));
        demux.apply(RouteChange::Learn(addr(1), victim));
        // The spoofed STUN reaches the thief's session, which verifies it…
        assert_eq!(demux.route(addr(1), &stun("voleur:x")), Some(thief));
        // … but the address stays with the victim.
        demux.apply(RouteChange::Learn(addr(1), thief));
        assert_eq!(demux.route(addr(1), b"srtp"), Some(victim));
        // Freed by the closing of the session, it can be taken again.
        demux.apply(RouteChange::Forget(victim));
        demux.apply(RouteChange::Learn(addr(1), thief));
        assert_eq!(demux.route(addr(1), b"srtp"), Some(thief));
    }

    /// Thousands of addresses of the same session do not grow the
    /// table: only the most recent ones stay.
    #[test]
    fn addresses_per_session_are_bounded() {
        let mut demux = Demux::default();
        let screen = key(1, MediaSession::Screen);
        for port in 1..=5000 {
            demux.apply(RouteChange::Learn(addr(port), screen));
        }
        assert_eq!(demux.known.len(), MAX_ADDRESSES_PER_SESSION);
        assert_eq!(demux.route(addr(5000), b"srtp"), Some(screen));
        assert_eq!(demux.route(addr(1), b"srtp"), None);
        // An address already retained does not count twice, and becomes the
        // most recent again: the address in use is not evicted.
        let oldest = 5001 - u16::try_from(MAX_ADDRESSES_PER_SESSION).unwrap();
        demux.apply(RouteChange::Learn(addr(oldest), screen));
        demux.apply(RouteChange::Learn(addr(9000), screen));
        assert_eq!(demux.addresses[&screen].len(), MAX_ADDRESSES_PER_SESSION);
        assert_eq!(demux.route(addr(oldest), b"srtp"), Some(screen));
        assert_eq!(demux.route(addr(oldest + 1), b"srtp"), None);
        demux.apply(RouteChange::Forget(screen));
        assert!(demux.known.is_empty() && demux.addresses.is_empty());
    }

    #[test]
    fn forgotten_session_is_no_longer_routed() {
        let mut demux = Demux::default();
        let voice = key(1, MediaSession::Voice);
        demux.apply(RouteChange::Register("ancien".into(), voice));
        assert_eq!(demux.route(addr(1), &stun("ancien:a")), Some(voice));
        demux.apply(RouteChange::Learn(addr(1), voice));
        demux.apply(RouteChange::Forget(voice));
        assert_eq!(demux.route(addr(1), b"srtp"), None);
        assert_eq!(demux.route(addr(1), &stun("ancien:a")), None);
        // Session reopened: new `ufrag`, the old one no longer routes.
        demux.apply(RouteChange::Register("nouveau".into(), voice));
        demux.apply(RouteChange::Register("renouvele".into(), voice));
        assert_eq!(demux.route(addr(1), &stun("nouveau:a")), None);
        assert_eq!(demux.route(addr(1), &stun("renouvele:a")), Some(voice));
    }
}
