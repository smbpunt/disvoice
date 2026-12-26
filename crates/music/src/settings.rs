//! Values given by the admin on the command line or in the environment.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use disvoice_protocol::DEFAULT_WEBSOCKET_PORT;
use rustls::pki_types::ServerName;
use tokio_tungstenite::tungstenite::http::uri::Authority;

/// Unreadable setting.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingError {
    /// Not `host`, `host:port` or `[ipv6]:port`.
    #[error("expected host, host:port or [ipv6]:port")]
    Address,
    /// Not `deno:/path` or `quickjs:/path`.
    #[error("expected deno:/absolute/path or quickjs:/absolute/path")]
    Engine,
}

/// Address of the Disvoice server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAddress {
    host: String,
    port: u16,
}

impl ServerAddress {
    /// Host name or IP address, without brackets.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// TCP port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Name for the TLS handshake.
    pub(crate) fn tls_name(&self) -> Result<ServerName<'static>, SettingError> {
        ServerName::try_from(self.host.clone()).map_err(|_| SettingError::Address)
    }
}

impl FromStr for ServerAddress {
    type Err = SettingError;

    /// Accepts `host`, `host:port`, `[ipv6]` and `[ipv6]:port`; the default
    /// port is that of the server.
    fn from_str(text: &str) -> Result<Self, SettingError> {
        let authority: Authority = text.trim().parse().map_err(|_| SettingError::Address)?;
        let port = match authority.port_u16() {
            Some(port) => port,
            // `host:` or a port that is not a number: refused, not guessed.
            None if authority.as_str() != authority.host() => return Err(SettingError::Address),
            None => DEFAULT_WEBSOCKET_PORT,
        };
        let host = authority.host();
        let host = host
            .strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'))
            .unwrap_or(host);
        let address = Self {
            host: host.to_owned(),
            port,
        };
        // `Authority` also accepts `user@host`: the name says no.
        address.tls_name()?;
        if authority.as_str().contains('@') {
            return Err(SettingError::Address);
        }
        Ok(address)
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

/// JavaScript engines `yt-dlp` can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    /// Deno: closed to files, network and programs by default.
    Deno,
    /// QuickJS-NG.
    QuickJs,
}

impl EngineKind {
    /// Name `yt-dlp` gives it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            EngineKind::Deno => "deno",
            EngineKind::QuickJs => "quickjs",
        }
    }
}

/// JavaScript engine the admin installed, for `yt-dlp` as a last resort. Its
/// path is absolute: `yt-dlp` runs in a folder of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engine {
    /// Which one.
    pub kind: EngineKind,
    /// Its executable.
    pub path: PathBuf,
}

impl FromStr for Engine {
    type Err = SettingError;

    /// Reads `deno:/path` or `quickjs:/path`.
    fn from_str(text: &str) -> Result<Self, SettingError> {
        let (name, path) = text.split_once(':').ok_or(SettingError::Engine)?;
        let kind = [EngineKind::Deno, EngineKind::QuickJs]
            .into_iter()
            .find(|kind| kind.name() == name)
            .ok_or(SettingError::Engine)?;
        let path = PathBuf::from(path);
        if !path.is_absolute() {
            return Err(SettingError::Engine);
        }
        Ok(Self { kind, path })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_read_or_refused() {
        for (text, host, port) in [
            ("example.org", "example.org", DEFAULT_WEBSOCKET_PORT),
            (" disvoice:7443 ", "disvoice", 7443),
            ("192.0.2.7:9000", "192.0.2.7", 9000),
            ("[2001:db8::1]", "2001:db8::1", DEFAULT_WEBSOCKET_PORT),
            ("[2001:db8::1]:9000", "2001:db8::1", 9000),
        ] {
            let address: ServerAddress = text.parse().unwrap();
            assert_eq!((address.host(), address.port()), (host, port), "{text}");
            assert_eq!(address.to_string().parse(), Ok(address), "{text}");
        }
        for text in [
            "",
            ":7443",
            "host:",
            "host:no",
            "host:70000",
            "me@host:7443",
            "wss://host",
            "host/music",
            "2001:db8::1",
            "a b",
        ] {
            assert_eq!(
                text.parse::<ServerAddress>(),
                Err(SettingError::Address),
                "{text}"
            );
        }
    }

    #[test]
    fn engines_are_read_or_refused() {
        let engine: Engine = "quickjs:/usr/bin/qjs".parse().unwrap();
        assert_eq!(engine.kind, EngineKind::QuickJs);
        assert_eq!(engine.path, PathBuf::from("/usr/bin/qjs"));
        let engine: Engine = "deno:/usr/bin/deno".parse().unwrap();
        assert_eq!(engine.kind, EngineKind::Deno);
        for text in ["", "deno", "deno:", "deno:bin/deno", "node:/usr/bin/node"] {
            assert_eq!(text.parse::<Engine>(), Err(SettingError::Engine), "{text}");
        }
    }
}
