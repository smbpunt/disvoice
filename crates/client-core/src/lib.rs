//! Bibliothèque client Disvoice, sans interface : identité locale,
//! connexion WebSocket TLS avec épinglage du certificat, authentification,
//! requêtes typées (canaux, chat, administration) et état local du serveur.
//!
//! Les fonctions de fichiers (identité, serveurs connus) sont synchrones :
//! les appeler hors d'une tâche asynchrone, ou via `spawn_blocking`.

#![warn(missing_docs)]

mod address;
mod connection;
mod files;
mod fingerprint;
mod identity;
mod known_servers;
mod requests;
mod state;
mod tls;
mod voice;

pub use address::{AddressError, ServerAddress};
pub use connection::{ConnectError, ConnectRequest, Connection, ConnectionError, Welcome, connect};
pub use fingerprint::{Fingerprint, FingerprintError};
pub use identity::{IDENTITY_FILE, Identity, IdentityError, IdentityOrigin, ImportMode};
pub use known_servers::{KNOWN_SERVERS_FILE, KnownServers, KnownServersError};
pub use requests::HistoryPage;
pub use state::ServerState;
pub use voice::{IncomingFrame, OutgoingFrame, SAMPLES_PER_FRAME, VoiceError, VoiceSession};
