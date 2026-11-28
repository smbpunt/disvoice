//! Bibliothèque client Disvoice, sans interface : identité locale,
//! connexion WebSocket TLS avec épinglage du certificat, authentification,
//! requêtes typées (canaux, chat, administration, vocal), état local du
//! serveur, liste des serveurs ajoutés, gestionnaire multi-serveurs avec
//! reconnexion automatique, transport vocal, chaîne audio (capture,
//! traitement, Opus, lecture) et modèle de l'application graphique
//! ([`app`]).
//!
//! Les fonctions de fichiers (identité, serveurs connus, journaux) sont
//! synchrones :
//! les appeler hors d'une tâche asynchrone, ou via `spawn_blocking`.

#![warn(missing_docs)]

mod address;
pub mod app;
mod audio;
mod connection;
mod files;
mod fingerprint;
mod identity;
mod known_servers;
mod logs;
mod requests;
mod server_list;
mod servers;
mod state;
mod tls;
mod voice;

pub use address::{AddressError, ServerAddress};
pub use audio::{
    AudioEngine, AudioError, AudioSettings, CueKind, CueVolume, DeviceChoice, DeviceInfo, Level,
    MicGain, MuteState, Toggle, UserVolume, VoiceLink, VoiceThreshold,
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
