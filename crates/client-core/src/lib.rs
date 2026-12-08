//! Bibliothèque client Disvoice, sans interface : identité locale,
//! connexion WebSocket TLS avec épinglage du certificat, authentification,
//! requêtes typées (canaux, chat, administration, vocal), état local du
//! serveur, liste des serveurs ajoutés, gestionnaire multi-serveurs avec
//! reconnexion automatique, transport vocal, outils d'administration
//! partagés par le MCP et le bot ([`admin_tools`]), chaîne audio (capture,
//! traitement, Opus, lecture) et modèle de l'application graphique (`app`).
//! Aussi : analyse du lien d'invitation `disvoice://` (module `invite`) et
//! contrat de l'écoute de la touche de push-to-talk et des raccourcis
//! globaux ([`InputListener`]),
//! implémenté pour chaque système par `disvoice-platform`.
//!
//! La chaîne audio dépend de la feature `audio`, active par défaut : sans
//! elle, la bibliothèque se compile sans cpal, Opus ni
//! webrtc-audio-processing. La chaîne de partage d'écran ([`media`]) et
//! `app`, qui s'en sert, dépendent de la feature `share`, active par défaut,
//! qui implique `audio`. La
//! réduction de bruit « Avancée » (DeepFilterNet, [`DeepFilter`]) dépend de
//! la feature `deepfilter`, que seul le client graphique active.
//!
//! Les fonctions de fichiers (identité, serveurs connus, journaux) sont
//! synchrones :
//! les appeler hors d'une tâche asynchrone, ou via `spawn_blocking`.

#![warn(missing_docs)]

mod address;
pub mod admin_tools;
#[cfg(feature = "share")]
pub mod app;
#[cfg(feature = "audio")]
mod audio;
mod connection;
mod files;
mod fingerprint;
pub mod i18n;
mod identity;
mod input;
#[cfg(feature = "share")]
mod invite;
mod known_servers;
mod logs;
#[cfg(feature = "share")]
pub mod media;
mod passwords;
mod requests;
mod server_list;
mod servers;
mod state;
mod tls;
mod voice;

pub use address::{AddressError, ServerAddress};
#[cfg(feature = "audio")]
pub use audio::{
    Activation, AudioEngine, AudioError, AudioSettings, BoundedSetting, CueKind, CueVolume,
    DeviceChoice, DeviceInfo, Level, MicGain, MuteState, NoiseReduction, Toggle, UserVolume,
    VoiceLink, VoiceThreshold,
};
#[cfg(feature = "deepfilter")]
pub use audio::{DeepFilter, HostedDeepFilter};
pub use connection::{ConnectError, ConnectRequest, Connection, ConnectionError, Welcome, connect};
pub use fingerprint::{Fingerprint, FingerprintError};
pub use identity::{IDENTITY_FILE, Identity, IdentityError, IdentityOrigin, ImportMode};
pub use input::{
    InputBinding, InputError, InputEvent, InputListener, InputSink, KeyName, KeyState,
    KeyboardStyle, ModifierKey, Modifiers, MouseButton, Refusals, Shortcut, ShortcutAction,
    ShortcutError, ShortcutLine, Shortcuts, WatchList,
};
pub use known_servers::{KNOWN_SERVERS_FILE, KnownServers, KnownServersError};
pub use logs::{LOG_FILE, log_file, open_log_file};
pub use requests::{ConfigOutcome, HistoryPage, ServerConfig};
pub use server_list::{Added, SERVER_LIST_FILE, SavedServer, ServerList, ServerListError};
pub use servers::{
    AlreadyAdded, ConnectionStatus, Jitter, Keepalive, ManagerOptions, PendingRequest,
    ReconnectPolicy, RequestError, RetryCause, ServerEvent, ServerEventKind, ServerFrame, ServerId,
    ServerManager, StopReason, SystemJitter, UnusableAddress, VoiceIo, VoiceSender, VoiceStatus,
};
pub use state::ServerState;
pub use voice::{IncomingFrame, OutgoingFrame, SAMPLES_PER_FRAME, VoiceError, VoiceSession};
