//! Serveur vocal Disvoice : configuration TOML, base SQLite, WebSocket TLS,
//! authentification par défi signé, registre des sessions.
//!
//! Le binaire `disvoice-server` n'est qu'une fine couche autour de [`start`].

#![warn(missing_docs)]

mod auth;
mod bootstrap;
mod clock;
mod config;
mod files;
mod hub;
mod net;
mod random;
mod rights;
mod server;
mod server_info;
mod storage;

pub use clock::{Clock, ManualClock, SystemClock};
pub use config::{
    ChannelSetting, Config, ConfigError, DEFAULT_CONFIG, InitialCategory, InitialChannel, MaxUsers,
    NetworkConfig,
};
pub use net::tls::TlsError;
pub use random::RandomError;
pub use server::{RunningServer, ServerOptions, StartError, start};
pub use storage::StoreError;
