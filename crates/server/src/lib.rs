//! Serveur vocal Disvoice : configuration TOML, base SQLite, WebSocket TLS,
//! authentification par défi signé, registre des sessions.
//!
//! Le binaire `disvoice-server` n'est qu'une fine couche autour de [`start`].

#![warn(missing_docs)]

mod administration;
mod announce;
mod auth;
mod bootstrap;
mod chat;
mod clock;
mod config;
mod files;
mod hub;
mod layout;
mod mirror;
mod moderation;
mod net;
mod provisioning;
mod random;
mod rights;
mod server;
mod server_info;
mod storage;
mod throttle;
mod view;
mod voice;

pub use clock::{Clock, ManualClock, SystemClock};
pub use config::{
    Config, ConfigError, DEFAULT_CONFIG, MaxUsers, NetworkConfig, PublicAddressError,
    PublicAudioAddress,
};
pub use net::tls::TlsError;
pub use random::RandomError;
pub use server::{
    ConfigSource, DEFAULT_POLL_INTERVAL, RunningServer, ServerOptions, StartError, start,
};
pub use storage::StoreError;
