//! Adresse audio publique annoncée aux clients (NAT, Docker), validée à
//! la lecture de la configuration. Un nom d'hôte est résolu par le module
//! `announce`, pas ici.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::str::FromStr;

/// Longueur maximale d'un nom d'hôte (RFC 1035).
const MAX_NAME_LEN: usize = 253;
/// Longueur maximale d'un label de nom d'hôte.
const MAX_LABEL_LEN: usize = 63;

/// Adresse publique du port audio : une IP ou un nom d'hôte, avec un port
/// facultatif quand le port publié diffère du port d'écoute (redirection
/// de la box, Docker).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicAudioAddress {
    host: PublicHost,
    port: Option<u16>,
}

/// Hôte de l'adresse publique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PublicHost {
    /// Adresse IP, annoncée telle quelle.
    Ip(IpAddr),
    /// Nom d'hôte (ex. DNS dynamique), résolu régulièrement.
    Name(HostName),
}

/// Nom d'hôte DNS valide (RFC 1123), en minuscules, point final éventuel
/// conservé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HostName(String);

impl HostName {
    /// Le nom, tel que passé au résolveur.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for HostName {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if is_host_name(text) {
            Ok(Self(text.to_ascii_lowercase()))
        } else {
            Err(())
        }
    }
}

impl fmt::Display for HostName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Adresse publique illisible ou inutilisable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PublicAddressError {
    /// Ni une IP, ni un nom d'hôte, avec ou sans port.
    #[error(
        "« {0} » n'est ni une adresse IP ni un nom d'hôte ; formes admises : 203.0.113.7, \
         [2001:db8::1], nom.exemple.org, suivies ou non de :port (nom accentué : l'écrire \
         en punycode xn--…)"
    )]
    Unreadable(String),
    /// Adresse « toutes les interfaces » : les clients ne peuvent pas la joindre.
    #[error("l'adresse publique ne peut pas être 0.0.0.0 ou ::")]
    Unspecified,
    /// Port 0.
    #[error("le port de l'adresse publique ne peut pas être 0")]
    ZeroPort,
}

impl PublicAudioAddress {
    /// Hôte à annoncer (ou à résoudre).
    pub(crate) fn host(&self) -> &PublicHost {
        &self.host
    }

    /// Port annoncé : celui donné, sinon le port d'écoute.
    pub fn port_or(&self, listening_port: u16) -> u16 {
        self.port.unwrap_or(listening_port)
    }
}

impl FromStr for PublicAudioAddress {
    type Err = PublicAddressError;

    /// Accepte `IP`, `IP:port`, `IPv6`, `[IPv6]`, `[IPv6]:port`, `nom` et
    /// `nom:port`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let bare = text
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .unwrap_or(text);
        let (host, port) = match (bare.parse::<IpAddr>(), text.parse::<SocketAddr>()) {
            (Ok(ip), _) => (PublicHost::Ip(ip), None),
            (Err(_), Ok(address)) => (PublicHost::Ip(address.ip()), Some(address.port())),
            (Err(_), Err(_)) => parse_name(text)?,
        };
        if matches!(host, PublicHost::Ip(ip) if ip.is_unspecified()) {
            return Err(PublicAddressError::Unspecified);
        }
        if port == Some(0) {
            return Err(PublicAddressError::ZeroPort);
        }
        Ok(Self { host, port })
    }
}

/// `nom` ou `nom:port`.
fn parse_name(text: &str) -> Result<(PublicHost, Option<u16>), PublicAddressError> {
    let unreadable = || PublicAddressError::Unreadable(text.to_owned());
    let (name, port) = match text.rsplit_once(':') {
        Some((name, port)) => (name, Some(port.parse::<u16>().map_err(|_| unreadable())?)),
        None => (text, None),
    };
    let name = name.parse().map_err(|()| unreadable())?;
    Ok((PublicHost::Name(name), port))
}

/// Nom d'hôte valide (RFC 1123) : 253 caractères au plus, labels de 1 à
/// 63 lettres ASCII, chiffres et tirets, sans tiret au bord, séparés par
/// des points. Le dernier label contient une lettre (RFC 3696, § 2) : un
/// nom tout en chiffres comme `1.2.3` serait pris pour une IP.
fn is_host_name(name: &str) -> bool {
    let name = name.strip_suffix('.').unwrap_or(name);
    let label_ok = |label: &str| {
        !label.is_empty()
            && label.len() <= MAX_LABEL_LEN
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    let last_has_letter = name
        .rsplit('.')
        .next()
        .is_some_and(|last| last.bytes().any(|b| b.is_ascii_alphabetic()));
    !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name.split('.').all(label_ok)
        && last_has_letter
}

impl fmt::Display for PublicAudioAddress {
    /// Forme relue par [`FromStr`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.host, self.port) {
            (PublicHost::Ip(ip), Some(port)) => SocketAddr::new(*ip, port).fmt(f),
            (PublicHost::Ip(ip), None) => ip.fmt(f),
            (PublicHost::Name(name), Some(port)) => write!(f, "{name}:{port}"),
            (PublicHost::Name(name), None) => name.fmt(f),
        }
    }
}

impl TryFrom<String> for PublicAudioAddress {
    type Error = PublicAddressError;
    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str, port: Option<u16>) -> PublicAudioAddress {
        PublicAudioAddress {
            host: PublicHost::Name(HostName(text.to_owned())),
            port,
        }
    }

    #[test]
    fn host_names_are_accepted_with_or_without_port() {
        assert_eq!("ts.smbpunt.fr".parse(), Ok(name("ts.smbpunt.fr", None)));
        assert_eq!(
            "TS.Exemple.org:9000".parse(),
            Ok(name("ts.exemple.org", Some(9000)))
        );
        assert_eq!("localhost".parse(), Ok(name("localhost", None)));
        assert_eq!("exemple.org.".parse(), Ok(name("exemple.org.", None)));
        assert_eq!("xn--caf-dma.fr".parse(), Ok(name("xn--caf-dma.fr", None)));
        let longest = [
            "a".repeat(63),
            "b".repeat(63),
            "c".repeat(63),
            "d".repeat(61),
        ]
        .join(".");
        assert_eq!(longest.len(), MAX_NAME_LEN);
        assert!(longest.parse::<PublicAudioAddress>().is_ok());
    }

    #[test]
    fn bracketed_ipv6_without_port_is_accepted() {
        let parsed: PublicAudioAddress = "[2001:db8::1]".parse().unwrap();
        assert_eq!(parsed.to_string(), "2001:db8::1");
        assert_eq!(parsed.port_or(7444), 7444);
    }

    #[test]
    fn invalid_host_names_are_refused() {
        for invalid in [
            "",
            "exemple..org",
            "-exemple.org",
            "exemple-.org",
            "ex_emple.org",
            "1.2.3",
            "exemple.org:",
            "exemple.org:abc",
            "exemple.org:70000",
            "http://exemple.org",
            "café.fr",
            "2001:db8::1:9000:",
        ] {
            assert!(
                invalid.parse::<PublicAudioAddress>().is_err(),
                "devrait échouer : {invalid}"
            );
        }
        let too_long_label = format!("{}.org", "a".repeat(MAX_LABEL_LEN + 1));
        let too_long_name = [
            "a".repeat(63),
            "b".repeat(63),
            "c".repeat(63),
            "d".repeat(62),
        ]
        .join(".");
        for invalid in [too_long_label, too_long_name] {
            assert!(invalid.parse::<PublicAudioAddress>().is_err(), "{invalid}");
        }
        assert_eq!(
            "exemple.org:0".parse::<PublicAudioAddress>(),
            Err(PublicAddressError::ZeroPort)
        );
    }

    #[test]
    fn display_reads_back() {
        for text in [
            "203.0.113.7",
            "203.0.113.7:9000",
            "[2001:db8::1]:9000",
            "ts.smbpunt.fr",
            "ts.smbpunt.fr:9000",
        ] {
            let parsed: PublicAudioAddress = text.parse().unwrap();
            assert_eq!(parsed.to_string(), text);
        }
    }
}
