//! Refused addresses (F405), pure, and the only way to build the address a
//! connector receives. No exception: not for the loopback, not for tests,
//! not for an admin list.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use super::error::OutboundError;
use super::target::{HTTP_PORT, HTTPS_PORT, TargetRefusal};

/// Refused IPv4 ranges (list of `docs/v1.9/plan.md`, broadcast included).
const REFUSED_V4: [(Ipv4Addr, u8); 16] = [
    (Ipv4Addr::new(0, 0, 0, 0), 8),
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    (Ipv4Addr::new(168, 63, 129, 16), 32),
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    (Ipv4Addr::new(192, 0, 2, 0), 24),
    (Ipv4Addr::new(192, 88, 99, 0), 24),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    (Ipv4Addr::new(198, 51, 100, 0), 24),
    (Ipv4Addr::new(203, 0, 113, 0), 24),
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
];

/// The only IPv6 addresses that may be accepted: global unicast.
const GLOBAL_V6: (Ipv6Addr, u8) = (Ipv6Addr::new(0x2000, 0, 0, 0, 0, 0, 0, 0), 3);

/// Refused ranges inside [`GLOBAL_V6`]: special uses and Teredo, 6to4
/// (an IPv4 inside), documentation.
const REFUSED_GLOBAL_V6: [(Ipv6Addr, u8); 4] = [
    (Ipv6Addr::new(0x2001, 0, 0, 0, 0, 0, 0, 0), 23),
    (Ipv6Addr::new(0x2001, 0x0db8, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x2002, 0, 0, 0, 0, 0, 0, 0), 16),
    (Ipv6Addr::new(0x3fff, 0, 0, 0, 0, 0, 0, 0), 20),
];

/// Whether `address` is refused: one of the ranges, or an address of the
/// server itself (`own`).
pub(crate) fn is_refused(address: IpAddr, own: &[IpAddr]) -> bool {
    if own.contains(&address) {
        return true;
    }
    match address {
        IpAddr::V4(v4) => REFUSED_V4
            .iter()
            .any(|&(network, bits)| v4_in(v4, network, bits)),
        IpAddr::V6(v6) => {
            let (global, bits) = GLOBAL_V6;
            !v6_in(v6, global, bits)
                || REFUSED_GLOBAL_V6
                    .iter()
                    .any(|&(network, bits)| v6_in(v6, network, bits))
        }
    }
}

fn v4_in(address: Ipv4Addr, network: Ipv4Addr, bits: u8) -> bool {
    let mask = u32::MAX.checked_shl(32 - u32::from(bits)).unwrap_or(0);
    u32::from(address) & mask == u32::from(network) & mask
}

fn v6_in(address: Ipv6Addr, network: Ipv6Addr, bits: u8) -> bool {
    let mask = u128::MAX.checked_shl(128 - u32::from(bits)).unwrap_or(0);
    u128::from(address) & mask == u128::from(network) & mask
}

/// An address and port that passed the rule of F405, on port 80 or 443:
/// the only thing a [`super::Connect`] ever receives, never a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VerifiedAddress(SocketAddr);

impl VerifiedAddress {
    /// Applies the rule of F405 to `address`, `own` being the addresses of
    /// the server itself; the port must be 80 or 443 (F402).
    pub fn check(address: SocketAddr, own: &[IpAddr]) -> Result<Self, OutboundError> {
        if address.port() != HTTP_PORT && address.port() != HTTPS_PORT {
            return Err(OutboundError::RefusedTarget(TargetRefusal::Port));
        }
        if is_refused(address.ip(), own) {
            return Err(OutboundError::RefusedAddress);
        }
        Ok(Self(address))
    }

    /// The address and port.
    pub fn socket_addr(&self) -> SocketAddr {
        self.0
    }

    /// The address.
    pub fn ip(&self) -> IpAddr {
        self.0.ip()
    }
}
