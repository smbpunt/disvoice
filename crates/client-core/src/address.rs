//! Adresse d'un serveur saisie par l'utilisateur (F01).

use std::fmt;
use std::str::FromStr;

use disvoice_protocol::DEFAULT_WEBSOCKET_PORT;

/// Hôte et port TCP d'un serveur.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ServerAddress {
    host: String,
    port: u16,
}

/// Adresse illisible.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    /// Hôte vide.
    #[error("hôte manquant")]
    MissingHost,
    /// Port non numérique ou hors bornes.
    #[error("port invalide")]
    InvalidPort,
    /// Crochet IPv6 non refermé.
    #[error("adresse IPv6 mal formée")]
    InvalidIpv6,
}

impl ServerAddress {
    /// Construit une adresse ; l'hôte est mis en minuscules.
    pub fn new(host: &str, port: u16) -> Result<Self, AddressError> {
        let host = host.trim().to_lowercase();
        if host.is_empty() {
            return Err(AddressError::MissingHost);
        }
        Ok(Self { host, port })
    }

    /// Nom d'hôte ou adresse IP, sans crochets.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Port TCP du WebSocket.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl FromStr for ServerAddress {
    type Err = AddressError;

    /// Accepte `hôte`, `hôte:port`, `[ipv6]` et `[ipv6]:port` ; le port par
    /// défaut est celui du protocole.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let (host, port) = if let Some(rest) = text.strip_prefix('[') {
            let (host, after) = rest.split_once(']').ok_or(AddressError::InvalidIpv6)?;
            let port = match after {
                "" => None,
                other => Some(other.strip_prefix(':').ok_or(AddressError::InvalidPort)?),
            };
            (host, port)
        } else if text.matches(':').count() > 1 {
            // IPv6 sans crochets ni port.
            (text, None)
        } else {
            match text.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (text, None),
            }
        };
        let port = match port {
            Some(port) => port.parse().map_err(|_| AddressError::InvalidPort)?,
            None => DEFAULT_WEBSOCKET_PORT,
        };
        Self::new(host, port)
    }
}

impl fmt::Display for ServerAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.host.contains(':') {
            write!(f, "[{}]:{}", self.host, self.port)
        } else {
            write!(f, "{}:{}", self.host, self.port)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> ServerAddress {
        text.parse().unwrap()
    }

    #[test]
    fn parses_common_forms() {
        assert_eq!(
            parse("Example.org:9000"),
            ServerAddress::new("example.org", 9000).unwrap()
        );
        assert_eq!(parse("example.org").port(), DEFAULT_WEBSOCKET_PORT);
        assert_eq!(
            parse("[::1]:8000"),
            ServerAddress::new("::1", 8000).unwrap()
        );
        assert_eq!(parse("[::1]").port(), DEFAULT_WEBSOCKET_PORT);
        assert_eq!(parse("::1").host(), "::1");
        assert_eq!(parse("[::1]:8000").to_string(), "[::1]:8000");
        assert_eq!(parse("127.0.0.1:1").to_string(), "127.0.0.1:1");
    }

    #[test]
    fn rejects_invalid_forms() {
        assert_eq!("".parse::<ServerAddress>(), Err(AddressError::MissingHost));
        assert_eq!(
            "host:abc".parse::<ServerAddress>(),
            Err(AddressError::InvalidPort)
        );
        assert_eq!(
            "host:70000".parse::<ServerAddress>(),
            Err(AddressError::InvalidPort)
        );
        assert_eq!(
            "[::1".parse::<ServerAddress>(),
            Err(AddressError::InvalidIpv6)
        );
    }
}
