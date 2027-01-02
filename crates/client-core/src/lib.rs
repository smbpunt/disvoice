//! Disvoice client library, without UI: local identity,
//! TLS WebSocket connection with certificate pinning, authentication,
//! typed requests (channels, chat, administration, voice), local server
//! state, list of added servers, multi-server manager with
//! automatic reconnection, voice transport, administration tools
//! shared by the MCP and the bot ([`admin_tools`]), audio chain (capture,
//! processing, Opus, playback) and graphical application model (`app`).
//! Also: parsing of the `disvoice://` invitation link (`invite` module) and
//! contract of the push-to-talk key and global shortcut listening
//! ([`InputListener`]),
//! implemented for each system by `disvoice-platform`, as is the system idle
//! reading of the automatic "Away" ([`presence`]), and the icon near the
//! clock, the Dock or taskbar badge and the launch at session start
//! ([`desktop`]), and the YouTube player in its web component (`player`).
//!
//! The audio chain depends on the `audio` feature, on by default: without
//! it, the library builds without cpal, Opus or
//! webrtc-audio-processing. The screen-share chain ([`media`]) and
//! `app`, which uses it, depend on the `share` feature, on by default,
//! which implies `audio`. The
//! "Advanced" noise reduction (DeepFilterNet, [`DeepFilter`]) depends on
//! the `deepfilter` feature, which only the graphical client enables.
//!
//! The file functions (identity, known servers, logs) are
//! synchronous:
//! call them outside an async task, or through `spawn_blocking`.

#![warn(missing_docs)]

mod address;
pub mod admin_tools;
#[cfg(feature = "share")]
pub mod app;
#[cfg(feature = "audio")]
mod audio;
mod civil_date;
mod connection;
mod cut;
pub mod desktop;
mod files;
mod fingerprint;
pub mod i18n;
mod identity;
mod inbox;
mod input;
#[cfg(feature = "share")]
mod invite;
mod known_servers;
mod logs;
#[cfg(feature = "share")]
pub mod media;
#[cfg(feature = "share")]
mod notify;
#[cfg(test)]
#[path = "../../server/tests/common/open.rs"]
mod open_server;
mod passwords;
#[cfg(feature = "share")]
pub mod player;
pub mod presence;
#[cfg(feature = "share")]
mod profile;
mod requests;
mod server_list;
mod servers;
mod state;
mod tcp;
#[cfg(test)]
mod test_gate;
#[cfg(test)]
mod test_observer;
mod tls;
mod voice;

pub use address::{AddressError, ServerAddress};
#[cfg(feature = "audio")]
pub use audio::{
    Activation, AudioEngine, AudioError, AudioSettings, BoundedSetting, CueCategory, CueKind,
    CueVolume, DeviceChoice, DeviceInfo, Level, MicGain, MuteState, NoiseReduction, Toggle,
    UserVolume, VoiceLink, VoiceThreshold,
};
#[cfg(feature = "deepfilter")]
pub use audio::{DeepFilter, HostedDeepFilter};
pub use civil_date::UtcDateTime;
pub use connection::{ConnectError, ConnectRequest, Connection, ConnectionError, Welcome, connect};
pub use fingerprint::{Fingerprint, FingerprintError};
pub use identity::{IDENTITY_FILE, Identity, IdentityError, IdentityOrigin, ImportMode};
pub use input::{
    InputBinding, InputError, InputEvent, InputListener, InputSink, KeyName, KeyState,
    KeyboardStyle, MicKeys, ModifierKey, Modifiers, MouseButton, Refusals, Shortcut,
    ShortcutAction, ShortcutError, ShortcutLine, Shortcuts, WatchList,
};
pub use known_servers::{KNOWN_SERVERS_FILE, KnownServers, KnownServersError};
pub use logs::{LOG_FILE, log_file, open_log_file};
pub use requests::{ConfigOutcome, HistoryPage, ServerConfig};
pub use server_list::{Added, SERVER_LIST_FILE, SavedServer, ServerList, ServerListError};
pub use servers::{
    AlreadyAdded, ConnectionStatus, Jitter, Keepalive, ManagerOptions, Outdated, PendingRequest,
    ReconnectPolicy, RequestError, RetryCause, ServerEvent, ServerEventKind, ServerFrame, ServerId,
    ServerManager, StopReason, SystemJitter, UnusableAddress, VoiceIo, VoiceSender, VoiceStatus,
};
pub use state::{MicLock, Role, ServerState, WantedOfMine};
pub use voice::{
    IncomingFrame, MusicFrame, OutgoingFrame, SAMPLES_PER_FRAME, VoiceError, VoiceFrame,
    VoiceSession,
};
