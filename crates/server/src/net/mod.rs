//! Couche réseau : écoute TCP, TLS, WebSocket et cycle de vie des sessions.

pub(crate) mod dispatch;
pub(crate) mod handshake;
pub(crate) mod listener;
pub(crate) mod session;
pub(crate) mod tls;
pub(crate) mod transport;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;

use disvoice_protocol::ErrorCode;
use tokio::sync::{mpsc, oneshot};
use tokio_rustls::TlsAcceptor;

use crate::clock::Clock;
use crate::config::NetworkConfig;
use crate::hub::{HubHandle, LayoutRevisions};
use crate::mirror::MirrorLink;
use crate::storage::Database;
use crate::voice::{MuteRevisions, VoiceHandle};

/// Dépendances partagées par toutes les sessions.
pub(crate) struct Context {
    /// Réseau lu au démarrage (adresse publique imposée comprise) ; le
    /// reste de l'état vit en base.
    pub(crate) network: NetworkConfig,
    /// Dossier de données (base, certificat, sauvegardes).
    pub(crate) data_dir: PathBuf,
    /// Accès à la base.
    pub(crate) database: Database,
    /// Registre des sessions.
    pub(crate) hub: HubHandle,
    /// Tâche du vocal (présence et relais WebRTC).
    pub(crate) voice: VoiceHandle,
    /// Numéros des dispositions, dans l'ordre des écritures.
    pub(crate) layout_revisions: LayoutRevisions,
    /// Numéros des coupures de micro, dans l'ordre des écritures.
    pub(crate) mute_revisions: MuteRevisions,
    /// Horloge.
    pub(crate) clock: Arc<dyn Clock>,
    /// Accepteur TLS.
    pub(crate) tls: TlsAcceptor,
    /// Comptage des tentatives par la boucle d'écoute (limite par IP).
    pub(crate) attempts: mpsc::Sender<AttemptEvent>,
    /// Signal au fichier miroir après un changement de configuration.
    pub(crate) mirror: MirrorLink,
}

/// Événement de tentative de connexion, adressé à la boucle d'écoute qui
/// possède le limiteur.
pub(crate) enum AttemptEvent {
    /// Une adresse présente un `auth` : la tentative est comptée d'avance,
    /// ou refusée si l'adresse est bloquée.
    Begin {
        /// Adresse du client.
        ip: IpAddr,
        /// Accord, ou délai avant de pouvoir réessayer (secondes).
        reply: oneshot::Sender<Result<(), u64>>,
    },
    /// La tentative ouverte a réussi ou n'était pas suspecte.
    Forgive {
        /// Adresse du client.
        ip: IpAddr,
    },
    /// Échec avant même `auth` (trame illisible, délai dépassé…).
    Fail {
        /// Adresse du client.
        ip: IpAddr,
    },
}

/// Journalise une erreur interne et la masque au client.
pub(crate) fn internal(error: impl std::fmt::Display) -> ErrorCode {
    tracing::error!("erreur interne : {error}");
    ErrorCode::Internal
}
