//! Invitation link (F104 to F107): `disvoice://host:port?fp=<fingerprint>`.
//! Building and parsing, with no network or system: the link comes from a click
//! (text passed as is by the system) or a paste, so it is never
//! trusted. It carries neither password nor nickname.

use std::fmt;
use std::str::FromStr;

use crate::address::ServerAddress;
use crate::fingerprint::Fingerprint;

/// Maximum length of a link, in bytes: beyond it, it is refused without
/// being parsed.
pub const MAX_INVITE_LEN: usize = 512;

/// Link scheme, without the ":".
const SCHEME: &str = "disvoice";

/// Maximum length of a host name (DNS).
const MAX_HOST_LEN: usize = 253;

/// Maximum characters of an address shown for confirmation.
const MAX_SHOWN: usize = 60;

/// Valid invitation link: a server's address and its certificate
/// fingerprint, to be pinned from the first connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    address: ServerAddress,
    fingerprint: Fingerprint,
}

/// Refused link, with the reason shown to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InviteError {
    /// Plus de [`MAX_INVITE_LEN`] octets.
    #[error("lien trop long")]
    TooLong,
    /// Scheme other than `disvoice://`.
    #[error("ce n'est pas un lien disvoice://")]
    ForeignScheme,
    /// Missing host or with forbidden characters, credentials
    /// (`name@host`), path or fragment.
    #[error("adresse du serveur invalide")]
    InvalidHost,
    /// Missing, zero or out-of-range port.
    #[error("port invalide")]
    InvalidPort,
    /// No fingerprint (`fp=`): truncated link?
    #[error("empreinte du certificat absente, le lien est peut-être tronqué")]
    MissingFingerprint,
    /// Fingerprint that is not 64 hexadecimal characters.
    #[error("empreinte du certificat invalide, le lien est peut-être tronqué")]
    InvalidFingerprint,
    /// Unknown or repeated parameter.
    #[error("paramètre inattendu dans le lien")]
    UnexpectedParameter,
}

impl Invite {
    /// Link to this server, with its certificate fingerprint (F104).
    pub fn new(address: ServerAddress, fingerprint: Fingerprint) -> Self {
        Self {
            address,
            fingerprint,
        }
    }

    /// Server address.
    pub fn address(&self) -> &ServerAddress {
        &self.address
    }

    /// Certificate fingerprint to pin.
    pub fn fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }

    /// Does the text look like a link (even an invalid one)? Used to explain
    /// the refusal of a pasted link instead of an "invalid host".
    pub fn looks_like_link(text: &str) -> bool {
        let text = text.trim_start();
        text.get(..SCHEME.len() + 1)
            .is_some_and(|start| start.eq_ignore_ascii_case("disvoice:"))
    }
}

impl fmt::Display for Invite {
    /// `disvoice://host:port?fp=<64 hex>`, port always written.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{SCHEME}://{}?fp={}", self.address, self.fingerprint)
    }
}

impl FromStr for Invite {
    type Err = InviteError;

    /// Parses a clicked or pasted link. Surrounding blanks are ignored, the
    /// scheme is case-insensitive and a slash before `?` is
    /// tolerated (some messengers add it).
    fn from_str(text: &str) -> Result<Self, InviteError> {
        if text.len() > MAX_INVITE_LEN {
            return Err(InviteError::TooLong);
        }
        let text = text.trim();
        let rest = strip_scheme(text).ok_or(InviteError::ForeignScheme)?;
        let (authority, query) = match rest.split_once('?') {
            Some((authority, query)) => (authority, Some(query)),
            None => (rest, None),
        };
        let authority = authority.strip_suffix('/').unwrap_or(authority);
        let address = parse_authority(authority)?;
        let fingerprint = parse_query(query.ok_or(InviteError::MissingFingerprint)?)?;
        Ok(Self::new(address, fingerprint))
    }
}

/// Address to show for confirmation: an address that is too long is
/// shortened from the start ("…"), so that the end of the name, the real
/// domain, stays visible (`jeux.example.org.attaquant.net` must not be
/// read as `jeux.example.org…`).
pub(crate) fn shown_address(address: &ServerAddress) -> String {
    let text = address.to_string();
    let count = text.chars().count();
    if count <= MAX_SHOWN {
        return text;
    }
    let tail: String = text.chars().skip(count - (MAX_SHOWN - 1)).collect();
    format!("…{tail}")
}

/// Rest of the link after `disvoice://`, scheme case-insensitive.
fn strip_scheme(text: &str) -> Option<&str> {
    let (scheme, rest) = text.split_once("://")?;
    scheme.eq_ignore_ascii_case(SCHEME).then_some(rest)
}

/// `host:port` or `[ipv6]:port`; the port is mandatory, and no
/// credentials, path, fragment or `%` encoding get through.
fn parse_authority(authority: &str) -> Result<ServerAddress, InviteError> {
    let (host, port_text) = match authority.strip_prefix('[') {
        Some(rest) => {
            let (host, port) = rest.split_once("]:").ok_or(InviteError::InvalidPort)?;
            if host.is_empty() || !host.chars().all(|c| c.is_ascii_hexdigit() || c == ':') {
                return Err(InviteError::InvalidHost);
            }
            (host, port)
        }
        None => {
            let (host, port) = authority.rsplit_once(':').ok_or(InviteError::InvalidPort)?;
            if !is_host_name(host) {
                return Err(InviteError::InvalidHost);
            }
            (host, port)
        }
    };
    let port = match port_text.parse::<u16>() {
        // Re-read at write time: refuses `+80` or `080`.
        Ok(port) if port > 0 && port.to_string() == port_text => port,
        _ => return Err(InviteError::InvalidPort),
    };
    ServerAddress::new(host, port).map_err(|_| InviteError::InvalidHost)
}

/// Host name or IPv4: letters, digits, `-` and `.`, 253 characters at
/// most.
fn is_host_name(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= MAX_HOST_LEN
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// `fp=<64 hex>`, the only accepted parameter.
fn parse_query(query: &str) -> Result<Fingerprint, InviteError> {
    let mut fingerprint = None;
    for pair in query.split('&') {
        match pair.split_once('=') {
            Some(("fp", value)) if fingerprint.is_none() => {
                fingerprint = Some(parse_fingerprint(value)?);
            }
            _ => return Err(InviteError::UnexpectedParameter),
        }
    }
    fingerprint.ok_or(InviteError::MissingFingerprint)
}

fn parse_fingerprint(value: &str) -> Result<Fingerprint, InviteError> {
    if value.len() != 64 || !value.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(InviteError::InvalidFingerprint);
    }
    value.parse().map_err(|_| InviteError::InvalidFingerprint)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fingerprint() -> Fingerprint {
        Fingerprint::of_certificate(b"certificat")
    }

    fn link(rest: &str) -> String {
        format!("disvoice://{rest}")
    }

    /// F104: the built link has the expected form and reads back identically.
    #[test]
    fn a_made_link_reads_back() {
        let address = ServerAddress::new("Jeux.Example.org", 7443).unwrap();
        let invite = Invite::new(address.clone(), fingerprint());
        let text = invite.to_string();
        assert_eq!(
            text,
            format!("disvoice://jeux.example.org:7443?fp={}", fingerprint())
        );
        assert_eq!(text.parse::<Invite>(), Ok(invite));
        let ipv6 = Invite::new(ServerAddress::new("::1", 9000).unwrap(), fingerprint());
        assert_eq!(ipv6.to_string().parse::<Invite>(), Ok(ipv6.clone()));
        assert!(ipv6.to_string().starts_with("disvoice://[::1]:9000?fp="));
    }

    /// F105, F106: a valid link gives the host, port and fingerprint,
    /// whatever the case; blanks and trailing slash tolerated.
    #[test]
    fn a_valid_link_gives_address_and_fingerprint() {
        let upper = fingerprint().to_string().to_uppercase();
        let invite: Invite = format!("  DisVoice://Jeux.example.org:9000/?fp={upper}\n")
            .parse()
            .unwrap();
        assert_eq!(invite.address().to_string(), "jeux.example.org:9000");
        assert_eq!(invite.fingerprint(), fingerprint());
    }

    /// F105: a truncated link is refused, at every cut point.
    #[test]
    fn a_truncated_link_is_refused() {
        let full = Invite::new(
            ServerAddress::new("h.example", 7443).unwrap(),
            fingerprint(),
        )
        .to_string();
        for end in 0..full.len() {
            assert!(full[..end].parse::<Invite>().is_err(), "{}", &full[..end]);
        }
        assert_eq!(
            link("h.example:7443").parse::<Invite>(),
            Err(InviteError::MissingFingerprint)
        );
        let short = &fingerprint().to_string()[..63];
        assert_eq!(
            link(&format!("h.example:7443?fp={short}")).parse::<Invite>(),
            Err(InviteError::InvalidFingerprint)
        );
    }

    /// F105: beyond 512 bytes, the link is refused before parsing.
    #[test]
    fn a_too_long_link_is_refused() {
        let host = "a".repeat(MAX_INVITE_LEN);
        assert_eq!(
            link(&format!("{host}:1?fp={}", fingerprint())).parse::<Invite>(),
            Err(InviteError::TooLong)
        );
    }

    /// F105: wrong fingerprint (length, characters), refused.
    #[test]
    fn a_wrong_fingerprint_is_refused() {
        let good = fingerprint().to_string();
        for bad in [
            format!("{good}00"),
            format!("z{}", &good[1..]),
            String::new(),
            format!("+{}", &good[1..]),
        ] {
            assert_eq!(
                link(&format!("h:1?fp={bad}")).parse::<Invite>(),
                Err(InviteError::InvalidFingerprint),
                "{bad}"
            );
        }
    }

    /// F105: another scheme, or no scheme at all, is refused.
    #[test]
    fn a_foreign_scheme_is_refused() {
        let query = format!("fp={}", fingerprint());
        for text in [
            format!("https://h.example:7443?{query}"),
            format!("disvoicex://h:1?{query}"),
            format!("disvoice:h:1?{query}"),
            format!("h.example:7443?{query}"),
            String::new(),
        ] {
            assert_eq!(
                text.parse::<Invite>(),
                Err(InviteError::ForeignScheme),
                "{text}"
            );
        }
    }

    /// F104: no credentials, no path, no extra parameter; the port
    /// is mandatory.
    #[test]
    fn anything_else_in_the_link_is_refused() {
        let fp = fingerprint();
        let cases = [
            (
                format!("alice:secret@h:1?fp={fp}"),
                InviteError::InvalidHost,
            ),
            (format!("h/chemin:1?fp={fp}"), InviteError::InvalidHost),
            (format!("h%2e:1?fp={fp}"), InviteError::InvalidHost),
            (format!(":1?fp={fp}"), InviteError::InvalidHost),
            (format!("[zz]:1?fp={fp}"), InviteError::InvalidHost),
            (format!("h?fp={fp}"), InviteError::InvalidPort),
            (format!("h:0?fp={fp}"), InviteError::InvalidPort),
            (format!("h:070?fp={fp}"), InviteError::InvalidPort),
            (format!("h:70000?fp={fp}"), InviteError::InvalidPort),
            (
                format!("h:1?fp={fp}&pseudo=bob"),
                InviteError::UnexpectedParameter,
            ),
            (
                format!("h:1?fp={fp}&fp={fp}"),
                InviteError::UnexpectedParameter,
            ),
            (format!("h:1?fp={fp}#x"), InviteError::InvalidFingerprint),
        ];
        for (rest, expected) in cases {
            assert_eq!(link(&rest).parse::<Invite>(), Err(expected), "{rest}");
        }
    }

    /// A non-ASCII host (homograph: Cyrillic "е"), a blank in
    /// the host or an IPv6 zone are refused.
    #[test]
    fn lookalike_hosts_are_refused() {
        let fp = fingerprint();
        for rest in [
            format!("j\u{435}ux.example.org:1?fp={fp}"),
            format!("jeux.exampl\u{e9}.org:1?fp={fp}"),
            format!("je ux.example.org:1?fp={fp}"),
            format!("jeux.example.org :1?fp={fp}"),
            format!("[fe80::1%eth0]:1?fp={fp}"),
            format!("[fe80::1%25eth0]:1?fp={fp}"),
        ] {
            assert_eq!(
                link(&rest).parse::<Invite>(),
                Err(InviteError::InvalidHost),
                "{rest}"
            );
        }
    }

    /// A long address is shown shortened from the start: the real
    /// domain stays readable; a short address is unchanged.
    #[test]
    fn a_long_address_is_shown_by_its_end() {
        let short: ServerAddress = "jeux.example.org:9000".parse().unwrap();
        assert_eq!(shown_address(&short), "jeux.example.org:9000");
        let host = format!(
            "jeux.example.org.{}attaquant.net",
            "sous-domaine.".repeat(15)
        );
        let long = ServerAddress::new(&host, 9000).unwrap();
        let shown = shown_address(&long);
        assert_eq!(shown.chars().count(), MAX_SHOWN);
        assert!(shown.starts_with('…'));
        assert!(shown.ends_with(".attaquant.net:9000"), "{shown}");
    }

    #[test]
    fn links_are_recognised_before_parsing() {
        assert!(Invite::looks_like_link(" DISVOICE://tronqué"));
        assert!(!Invite::looks_like_link("jeux.example.org"));
        assert!(!Invite::looks_like_link("disv"));
    }
}
