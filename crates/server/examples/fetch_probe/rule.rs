//! Link -> target (F402) and refused addresses (F405), pure.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Unparsable,
    Scheme,
    Port,
    Credentials,
    NumericName,
    Address,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetHost {
    Name(String),
    Ip(IpAddr),
}

#[derive(Debug, Clone)]
pub struct Target {
    pub url: Url,
    pub host: TargetHost,
    pub port: u16,
    pub https: bool,
}

impl Target {
    pub fn host_header(&self) -> String {
        match &self.host {
            TargetHost::Name(n) => n.clone(),
            TargetHost::Ip(IpAddr::V4(v4)) => v4.to_string(),
            TargetHost::Ip(IpAddr::V6(v6)) => format!("[{v6}]"),
        }
    }
    pub fn path(&self) -> &str {
        &self.url[url::Position::BeforePath..url::Position::AfterQuery]
    }
}

pub fn target(link: &str) -> Result<Target, Refusal> {
    let url = Url::parse(link).map_err(|_| Refusal::Unparsable)?;
    target_of(url)
}

pub fn target_of(url: Url) -> Result<Target, Refusal> {
    let (https, default) = match url.scheme() {
        "http" => (false, 80),
        "https" => (true, 443),
        _ => return Err(Refusal::Scheme),
    };
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Refusal::Credentials);
    }
    // `url` drops the scheme's default port: any port left is another one.
    if url.port().is_some_and(|p| p != default) {
        return Err(Refusal::Port);
    }
    let host = match url.host() {
        Some(Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_ascii_lowercase();
            if numeric_looking(&d) {
                return Err(Refusal::NumericName);
            }
            TargetHost::Name(d)
        }
        Some(Host::Ipv4(v4)) => TargetHost::Ip(IpAddr::V4(v4)),
        Some(Host::Ipv6(v6)) => TargetHost::Ip(IpAddr::V6(v6)),
        None => return Err(Refusal::Unparsable),
    };
    if let TargetHost::Ip(ip) = host {
        if refused(ip, &[]) {
            return Err(Refusal::Address);
        }
    }
    Ok(Target {
        url,
        host,
        port: default,
        https,
    })
}

/// Safety net: a name whose last label is a number (decimal, octal, hex)
/// should have been turned into an address by `url`; refuse it anyway.
fn numeric_looking(d: &str) -> bool {
    let last = d.rsplit('.').next().unwrap_or("");
    !last.is_empty()
        && (last.bytes().all(|b| b.is_ascii_digit())
            || (last.starts_with("0x") && last[2..].bytes().all(|b| b.is_ascii_hexdigit())))
}

fn v4_in(ip: Ipv4Addr, net: [u8; 4], bits: u32) -> bool {
    let mask = if bits == 0 {
        0
    } else {
        u32::MAX << (32 - bits)
    };
    (u32::from(ip) & mask) == (u32::from(Ipv4Addr::from(net)) & mask)
}

fn v6_in(ip: Ipv6Addr, net: Ipv6Addr, bits: u32) -> bool {
    let mask = if bits == 0 {
        0
    } else {
        u128::MAX << (128 - bits)
    };
    (u128::from(ip) & mask) == (u128::from(net) & mask)
}

const V4_REFUSED: &[([u8; 4], u32)] = &[
    ([0, 0, 0, 0], 8),
    ([10, 0, 0, 0], 8),
    ([100, 64, 0, 0], 10),
    ([127, 0, 0, 0], 8),
    ([168, 63, 129, 16], 32),
    ([169, 254, 0, 0], 16),
    ([172, 16, 0, 0], 12),
    ([192, 0, 0, 0], 24),
    ([192, 0, 2, 0], 24),
    ([192, 88, 99, 0], 24),
    ([192, 168, 0, 0], 16),
    ([198, 18, 0, 0], 15),
    ([198, 51, 100, 0], 24),
    ([203, 0, 113, 0], 24),
    ([224, 0, 0, 0], 4),
    ([240, 0, 0, 0], 4),
];

pub fn refused(ip: IpAddr, own: &[IpAddr]) -> bool {
    if own.contains(&ip) {
        return true;
    }
    match ip {
        IpAddr::V4(v4) => V4_REFUSED.iter().any(|(n, b)| v4_in(v4, *n, *b)),
        IpAddr::V6(v6) => {
            let p = |s: &str| s.parse::<Ipv6Addr>().unwrap();
            !v6_in(v6, p("2000::"), 3)
                || v6_in(v6, p("2001::"), 23)
                || v6_in(v6, p("2001:db8::"), 32)
                || v6_in(v6, p("2002::"), 16)
                || v6_in(v6, p("3fff::"), 20)
        }
    }
}

/// Domain for the queue limits: last two labels, or the address.
pub fn domain(host: &TargetHost) -> String {
    match host {
        TargetHost::Ip(ip) => ip.to_string(),
        TargetHost::Name(n) => {
            let parts: Vec<&str> = n.rsplitn(3, '.').collect();
            if parts.len() >= 2 {
                format!("{}.{}", parts[1], parts[0])
            } else {
                n.clone()
            }
        }
    }
}
