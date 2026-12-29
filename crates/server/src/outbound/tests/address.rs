//! F405: the rule of refused addresses against a table written apart from
//! it, by a deterministic pseudo-random property test.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use crate::outbound::address::is_refused;
use crate::outbound::{OutboundError, VerifiedAddress};

/// Refused ranges, written from `docs/v1.9/plan.md` and independent from the
/// rule. IPv6: everything outside `2000::/3` is written as three ranges.
const TABLE: &[&str] = &[
    "0.0.0.0/8",
    "10.0.0.0/8",
    "100.64.0.0/10",
    "127.0.0.0/8",
    "168.63.129.16/32",
    "169.254.0.0/16",
    "172.16.0.0/12",
    "192.0.0.0/24",
    "192.0.2.0/24",
    "192.88.99.0/24",
    "192.168.0.0/16",
    "198.18.0.0/15",
    "198.51.100.0/24",
    "203.0.113.0/24",
    "224.0.0.0/4",
    "240.0.0.0/4",
    "::/3",
    "4000::/2",
    "8000::/1",
    "2001::/23",
    "2001:db8::/32",
    "2002::/16",
    "3fff::/20",
    // Named in F405, inside the ranges above.
    "::/128",
    "::1/128",
    "::ffff:0:0/96",
    "64:ff9b::/96",
    "64:ff9b:1::/48",
    "100::/64",
    "fc00::/7",
    "fe80::/10",
    "fec0::/10",
    "ff00::/8",
];

fn range(text: &str) -> (IpAddr, u32) {
    let (address, bits) = text.split_once('/').unwrap();
    (address.parse().unwrap(), bits.parse().unwrap())
}

fn in_range(address: IpAddr, (network, bits): (IpAddr, u32)) -> bool {
    match (address, network) {
        (IpAddr::V4(a), IpAddr::V4(n)) => {
            let mask = u32::MAX.checked_shl(32 - bits).unwrap_or(0);
            u32::from(a) & mask == u32::from(n) & mask
        }
        (IpAddr::V6(a), IpAddr::V6(n)) => {
            let mask = u128::MAX.checked_shl(128 - bits).unwrap_or(0);
            u128::from(a) & mask == u128::from(n) & mask
        }
        _ => false,
    }
}

fn in_table(address: IpAddr) -> bool {
    TABLE.iter().any(|text| in_range(address, range(text)))
}

/// xorshift64*: the same sequence at every run.
struct Sequence(u64);

impl Sequence {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn wide(&mut self) -> u128 {
        (u128::from(self.next()) << 64) | u128::from(self.next())
    }
}

/// Random addresses, anywhere, inside each range and around its edges.
fn samples(sequence: &mut Sequence) -> Vec<IpAddr> {
    let mut out = Vec::new();
    for _ in 0..20_000 {
        out.push(IpAddr::V4(Ipv4Addr::from(sequence.next() as u32)));
        out.push(IpAddr::V6(Ipv6Addr::from(sequence.wide())));
        // Global unicast, where most of the accepted addresses are.
        let global = (sequence.wide() >> 3) | (1 << 125);
        out.push(IpAddr::V6(Ipv6Addr::from(global)));
    }
    for text in TABLE {
        let (network, bits) = range(text);
        for _ in 0..200 {
            out.push(match network {
                IpAddr::V4(n) => {
                    let host = (sequence.next() as u32).checked_shr(bits).unwrap_or(0);
                    IpAddr::V4(Ipv4Addr::from(u32::from(n) | host))
                }
                IpAddr::V6(n) => {
                    let host = sequence.wide().checked_shr(bits).unwrap_or(0);
                    IpAddr::V6(Ipv6Addr::from(u128::from(n) | host))
                }
            });
        }
        out.extend(edges(network, bits));
    }
    out
}

/// The addresses just before and just after a range.
fn edges(network: IpAddr, bits: u32) -> Vec<IpAddr> {
    match network {
        IpAddr::V4(n) => {
            let first = u64::from(u32::from(n));
            [first.wrapping_sub(1), first + (1u64 << (32 - bits))]
                .into_iter()
                .filter_map(|edge| u32::try_from(edge).ok())
                .map(|edge| IpAddr::V4(Ipv4Addr::from(edge)))
                .collect()
        }
        IpAddr::V6(n) => {
            let first = u128::from(n);
            let after = 1u128
                .checked_shl(128 - bits)
                .map(|size| first.wrapping_add(size));
            [Some(first.wrapping_sub(1)), after]
                .into_iter()
                .flatten()
                .map(|edge| IpAddr::V6(Ipv6Addr::from(edge)))
                .collect()
        }
    }
}

/// F405, property: an address accepted by the rule is outside every range
/// of the table, and an address inside one is refused.
#[test]
fn an_accepted_address_is_outside_every_refused_range() {
    let mut sequence = Sequence(0x9e37_79b9_7f4a_7c15);
    let samples = samples(&mut sequence);
    let mut accepted = 0;
    for address in &samples {
        let refused = is_refused(*address, &[]);
        assert_eq!(refused, in_table(*address), "{address}");
        accepted += usize::from(!refused);
    }
    assert!(accepted > 10_000, "{accepted} accepted");
}

/// F405: the addresses of the server itself are refused, and only them.
#[test]
fn the_server_own_addresses_are_refused() {
    let own: IpAddr = "81.2.69.160".parse().unwrap();
    let other: IpAddr = "81.2.69.161".parse().unwrap();
    assert!(is_refused(own, &[own]));
    assert!(!is_refused(other, &[own]));
    let six: IpAddr = "2a01:4f8::7".parse().unwrap();
    assert!(is_refused(six, &[own, six]));
}

/// F402, F405: a verified address is on port 80 or 443 and passed the
/// rule; nothing else builds one.
#[test]
fn a_verified_address_needs_the_rule_and_a_web_port() {
    let public: IpAddr = "8.8.8.8".parse().unwrap();
    let verified = VerifiedAddress::check(SocketAddr::new(public, 443), &[]).unwrap();
    assert_eq!(verified.ip(), public);
    assert_eq!(verified.socket_addr().port(), 443);
    assert!(VerifiedAddress::check(SocketAddr::new(public, 80), &[]).is_ok());
    assert!(matches!(
        VerifiedAddress::check(SocketAddr::new(public, 8080), &[]),
        Err(OutboundError::RefusedTarget(_))
    ));
    let loopback: IpAddr = "127.0.0.1".parse().unwrap();
    assert_eq!(
        VerifiedAddress::check(SocketAddr::new(loopback, 80), &[]),
        Err(OutboundError::RefusedAddress)
    );
}
