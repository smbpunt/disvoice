//! Link -> target (F402): scheme, port, credentials and host, read by `url`.

use std::fmt;
use std::net::IpAddr;

use url::{Host, Position, Url};

/// Port of `http`.
pub(super) const HTTP_PORT: u16 = 80;
/// Port of `https`.
pub(super) const HTTPS_PORT: u16 = 443;

/// Scheme of a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scheme {
    /// `http`, port 80.
    Http,
    /// `https`, port 443, through TLS.
    Https,
}

impl Scheme {
    /// The only port allowed for the scheme.
    pub(crate) fn port(self) -> u16 {
        match self {
            Self::Http => HTTP_PORT,
            Self::Https => HTTPS_PORT,
        }
    }
}

/// Why a link is refused before any resolution (F402).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetRefusal {
    /// Not a URL with a host.
    Unparsable,
    /// Another scheme than `http` or `https`.
    Scheme,
    /// Another port than 80 for `http` or 443 for `https`.
    Port,
    /// A user name or a password before the host.
    Credentials,
    /// A host name made of digits that `url` did not turn into an address.
    NumericName,
}

impl fmt::Display for TargetRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Unparsable => "unparsable",
            Self::Scheme => "scheme",
            Self::Port => "port",
            Self::Credentials => "credentials",
            Self::NumericName => "numeric name",
        };
        f.write_str(text)
    }
}

/// Host of a target: a name to resolve, or an address written in the link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TargetHost {
    /// Lowercase ASCII name, without a final dot.
    Name(String),
    /// Address, whatever its spelling in the link.
    Address(IpAddr),
}

/// A link accepted by F402.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    url: Url,
    host: TargetHost,
    scheme: Scheme,
}

impl Target {
    /// Reads a link.
    pub(crate) fn parse(link: &str) -> Result<Self, TargetRefusal> {
        let url = Url::parse(link).map_err(|_| TargetRefusal::Unparsable)?;
        Self::from_url(url)
    }

    /// Checks a parsed link (a redirect, joined to the previous target).
    pub(crate) fn from_url(url: Url) -> Result<Self, TargetRefusal> {
        let scheme = match url.scheme() {
            "http" => Scheme::Http,
            "https" => Scheme::Https,
            _ => return Err(TargetRefusal::Scheme),
        };
        if !url.username().is_empty() || url.password().is_some() {
            return Err(TargetRefusal::Credentials);
        }
        // `url` drops the default port of the scheme: any port left is
        // another one.
        if url.port().is_some_and(|port| port != scheme.port()) {
            return Err(TargetRefusal::Port);
        }
        let host = match url.host() {
            Some(Host::Domain(name)) => TargetHost::Name(checked_name(name)?),
            Some(Host::Ipv4(address)) => TargetHost::Address(IpAddr::V4(address)),
            Some(Host::Ipv6(address)) => TargetHost::Address(IpAddr::V6(address)),
            None => return Err(TargetRefusal::Unparsable),
        };
        Ok(Self { url, host, scheme })
    }

    /// The link.
    pub(crate) fn url(&self) -> &Url {
        &self.url
    }

    /// The host.
    pub(crate) fn host(&self) -> &TargetHost {
        &self.host
    }

    /// The scheme.
    pub(crate) fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Port of the scheme (the only one allowed).
    pub(crate) fn port(&self) -> u16 {
        self.scheme.port()
    }

    /// Value of the `Host` header: the name, or the address (an IPv6
    /// between brackets).
    pub(crate) fn host_header(&self) -> String {
        match &self.host {
            TargetHost::Name(name) => name.clone(),
            TargetHost::Address(IpAddr::V4(address)) => address.to_string(),
            TargetHost::Address(IpAddr::V6(address)) => format!("[{address}]"),
        }
    }

    /// Path and query of the request, without the fragment.
    pub(crate) fn path_and_query(&self) -> &str {
        &self.url[Position::BeforePath..Position::AfterQuery]
    }
}

/// Name without its final dot (`evil.example.` is `evil.example`). A name
/// whose last label is a number should have been read as an address by
/// `url`: refused anyway, as a safety net.
fn checked_name(name: &str) -> Result<String, TargetRefusal> {
    let name = name.strip_suffix('.').unwrap_or(name).to_ascii_lowercase();
    if name.is_empty() || name.ends_with('.') {
        return Err(TargetRefusal::Unparsable);
    }
    let last = name.rsplit('.').next().unwrap_or_default();
    let hex = last
        .strip_prefix("0x")
        .is_some_and(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit()));
    if hex || last.bytes().all(|b| b.is_ascii_digit()) {
        return Err(TargetRefusal::NumericName);
    }
    Ok(name)
}
