//! Server address typed by the user (F01).

use std::fmt;
use std::str::FromStr;

use disvoice_protocol::DEFAULT_WEBSOCKET_PORT;

/// Host and TCP port of a server.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ServerAddress {
    host: String,
    port: u16,
}

/// Adresse illisible.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    /// Empty host.
    #[error("missing host")]
    MissingHost,
    /// Non-numeric or out-of-range port.
    #[error("port invalide")]
    InvalidPort,
    /// Unclosed IPv6 bracket.
    #[error("malformed IPv6 address")]
    InvalidIpv6,
}

impl ServerAddress {
    /// Builds an address; the host is lowercased.
    pub fn new(host: &str, port: u16) -> Result<Self, AddressError> {
        let host = host.trim().to_lowercase();
        if host.is_empty() {
            return Err(AddressError::MissingHost);
        }
        Ok(Self { host, port })
    }

    /// Host name or IP address, without brackets.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// TCP port of the WebSocket.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl FromStr for ServerAddress {
    type Err = AddressError;

    /// Accepts `host`, `host:port`, `[ipv6]` and `[ipv6]:port`; the default
    /// port is the protocol's.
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
            // IPv6 without brackets or port.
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
