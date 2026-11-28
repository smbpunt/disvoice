//! Adresse audio publique annoncée aux clients (NAT, Docker), validée à
//! la lecture de la configuration.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::str::FromStr;

use serde::Deserialize;

/// Adresse publique du port audio : une IP, avec un port facultatif quand
/// le port publié diffère du port d'écoute (redirection de la box, Docker).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct PublicAudioAddress {
    ip: IpAddr,
    port: Option<u16>,
}

/// Adresse publique illisible ou inutilisable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PublicAddressError {
    /// Ni une IP, ni une IP suivie d'un port.
    #[error("« {0} » n'est ni une adresse IP ni une adresse IP:port")]
    Unreadable(String),
    /// Adresse « toutes les interfaces » : les clients ne peuvent pas la joindre.
    #[error("l'adresse publique ne peut pas être 0.0.0.0 ou ::")]
    Unspecified,
    /// Port 0.
    #[error("le port de l'adresse publique ne peut pas être 0")]
    ZeroPort,
}

impl PublicAudioAddress {
    /// Adresse complète, avec le port d'écoute si aucun port n'est donné.
    pub fn resolve(self, listening_port: u16) -> SocketAddr {
        SocketAddr::new(self.ip, self.port.unwrap_or(listening_port))
    }
}

impl FromStr for PublicAudioAddress {
    type Err = PublicAddressError;

    /// Accepte `IP`, `IP:port`, `IPv6` et `[IPv6]:port`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let (ip, port) = match (text.parse::<IpAddr>(), text.parse::<SocketAddr>()) {
            (Ok(ip), _) => (ip, None),
            (Err(_), Ok(address)) => (address.ip(), Some(address.port())),
            (Err(_), Err(_)) => return Err(PublicAddressError::Unreadable(text.to_owned())),
        };
        if ip.is_unspecified() {
            return Err(PublicAddressError::Unspecified);
        }
        if port == Some(0) {
            return Err(PublicAddressError::ZeroPort);
        }
        Ok(Self { ip, port })
    }
}

impl fmt::Display for PublicAudioAddress {
    /// Forme relue par [`FromStr`] : `IP` ou `IP:port`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.port {
            Some(port) => SocketAddr::new(self.ip, port).fmt(f),
            None => self.ip.fmt(f),
        }
    }
}

impl TryFrom<String> for PublicAudioAddress {
    type Error = PublicAddressError;
    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}
