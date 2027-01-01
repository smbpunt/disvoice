//! Disvoice voice server: TOML configuration, SQLite database, TLS WebSocket,
//! authentication by signed challenge, session registry.
//!
//! The `disvoice-server` binary is only a thin layer around [`start`].

#![warn(missing_docs)]

mod administration;
mod agreement;
mod announce;
mod announcements;
mod attenuation;
mod auth;
mod bootstrap;
mod channel_settings;
mod chat;
mod cleanup;
mod clock;
mod config;
mod direct;
mod files;
mod gifs;
mod hub;
mod layout;
mod link_preview;
mod member_rate;
mod members;
mod mirror;
mod moderation;
mod music;
mod net;
pub mod outbound;
mod playback;
mod profile;
mod provisioning;
mod random;
mod rights;
mod roles;
mod server;
mod server_info;
mod server_photo;
mod server_theme;
mod storage;
mod throttle;
mod video_limits;
mod view;
mod voice;

pub use clock::{Clock, ManualClock, ManualTimer, SystemClock, SystemTimer, Timer};
pub use config::{
    Config, ConfigError, DEFAULT_CONFIG, MaxUsers, NetworkConfig, PublicAddressError,
    PublicAudioAddress, TOTAL_QUOTA_VARIABLE, TotalQuotaError, parse_total_quota_mb,
};
pub use net::tls::TlsError;
pub use random::RandomError;
pub use server::{
    ConfigSource, DEFAULT_POLL_INTERVAL, RunningServer, ServerOptions, StartError, start,
};
pub use storage::StoreError;
