//! Bibliothèque client Disvoice, sans interface : identité locale,
//! connexion WebSocket TLS avec épinglage du certificat, authentification,
//! requêtes typées (canaux, chat, administration, vocal), état local du
//! serveur, liste des serveurs ajoutés, gestionnaire multi-serveurs avec
//! reconnexion automatique, transport vocal, outils d'administration
//! partagés par le MCP et le bot ([`admin_tools`]), chaîne audio (capture,
//! traitement, Opus, lecture) et modèle de l'application graphique (`app`).
//!
//! La chaîne audio et `app` dépendent de la feature `audio`, active par
//! défaut : sans elle, la bibliothèque se compile sans cpal, Opus ni
//! webrtc-audio-processing. La chaîne de partage d'écran ([`media`]) dépend
//! de la feature `share`, active par défaut, qui implique `audio`.
//!
//! Les fonctions de fichiers (identité, serveurs connus, journaux) sont
//! synchrones :
//! les appeler hors d'une tâche asynchrone, ou via `spawn_blocking`.

#![warn(missing_docs)]

mod address;
pub mod admin_tools;
#[cfg(feature = "audio")]
pub mod app;
#[cfg(feature = "audio")]
mod audio;
mod connection;
mod files;
mod fingerprint;
mod identity;
mod known_servers;
mod logs;
#[cfg(feature = "share")]
pub mod media;
mod requests;
mod server_list;
mod servers;
mod state;
mod tls;
mod voice;

pub use address::{AddressError, ServerAddress};
#[cfg(feature = "audio")]
pub use audio::{
    Activation, AudioEngine, AudioError, AudioSettings, CueKind, CueVolume, DeviceChoice,
    DeviceInfo, InputBinding, InputError, InputEvent, InputListener, KeyName, KeyState, Level,
    MicGain, MouseButton, MuteState, NoiseReduction, Toggle, UserVolume, VoiceLink, VoiceThreshold,
};
pub use connection::{ConnectError, ConnectRequest, Connection, ConnectionError, Welcome, connect};
pub use fingerprint::{Fingerprint, FingerprintError};
pub use identity::{IDENTITY_FILE, Identity, IdentityError, IdentityOrigin, ImportMode};
pub use known_servers::{KNOWN_SERVERS_FILE, KnownServers, KnownServersError};
pub use logs::{LOG_FILE, log_file, open_log_file};
pub use requests::{ConfigOutcome, HistoryPage, ServerConfig};
pub use server_list::{Added, SERVER_LIST_FILE, SavedServer, ServerList, ServerListError};
pub use servers::{
    AlreadyAdded, ConnectionStatus, Jitter, Keepalive, ManagerOptions, PendingRequest,
    ReconnectPolicy, RequestError, RetryCause, ServerEvent, ServerEventKind, ServerFrame, ServerId,
    ServerManager, StopReason, SystemJitter, VoiceIo, VoiceSender, VoiceStatus,
};
pub use state::ServerState;
pub use voice::{IncomingFrame, OutgoingFrame, SAMPLES_PER_FRAME, VoiceError, VoiceSession};
