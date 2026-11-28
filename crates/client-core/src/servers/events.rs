//! Ce que le gestionnaire de serveurs expose : identifiants, événements
//! étiquetés par serveur et canaux des trames vocales.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use disvoice_protocol::{ChannelId, ErrorCode, ServerMessage};
use tokio::sync::{broadcast, mpsc, oneshot};

use super::policy::ConnectionStatus;
use crate::voice::{IncomingFrame, OutgoingFrame};

/// Identifiant d'un serveur ajouté au gestionnaire, propre à ce lancement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ServerId(pub(crate) u32);

impl fmt::Display for ServerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "serveur {}", self.0)
    }
}

/// Événement d'un serveur.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerEvent {
    /// Serveur concerné.
    pub server: ServerId,
    /// Ce qui s'est passé.
    pub kind: ServerEventKind,
}

/// Nature d'un événement de serveur.
#[derive(Debug, Clone, PartialEq)]
pub enum ServerEventKind {
    /// La connexion change d'état (F08).
    Status(ConnectionStatus),
    /// Connexion (ou reconnexion) établie : l'état du serveur vient d'être
    /// reconstruit depuis `welcome` (voir `ServerManager::state`).
    Synchronized,
    /// Message du serveur, déjà appliqué à son état (chat, présence…).
    Message(ServerMessage),
    /// Le transport vocal de ce serveur change d'état.
    Voice(VoiceStatus),
}

/// État du vocal sur un serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceStatus {
    /// Canal demandé, session WebRTC en cours d'ouverture.
    Joining(ChannelId),
    /// Session WebRTC établie : l'audio passe.
    Connected(ChannelId),
    /// Session perdue (connexion, ICE ou fermeture par le serveur) : le
    /// canal sera rejoint de nouveau dès que possible.
    Interrupted(ChannelId),
    /// La session échoue à répétition alors que la connexion au serveur
    /// vit : l'audio est sans doute injoignable (adresse audio annoncée par
    /// le serveur). Les essais continuent en arrière-plan.
    Unreachable(ChannelId),
    /// Plus dans aucun canal vocal sur ce serveur.
    Left,
    /// Le serveur refuse le canal (supprimé, devenu texte…) : abandon.
    Refused(ChannelId, ErrorCode),
}

/// Échec d'une requête passée par le gestionnaire.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RequestError {
    /// Serveur inconnu du gestionnaire.
    #[error("serveur inconnu")]
    UnknownServer,
    /// Pas connecté à ce serveur pour l'instant (reconnexion en cours).
    #[error("pas connecté")]
    NotConnected,
    /// La connexion n'est pas arrêtée : rien à relancer, ou plus pour la
    /// raison qui motivait la demande.
    #[error("connexion encore active")]
    StillRunning,
    /// La connexion a été coupée avant la réponse.
    #[error("connexion coupée avant la réponse")]
    Interrupted,
    /// Message réservé au gestionnaire (authentification, vocal) : passer
    /// par ses méthodes dédiées.
    #[error("message géré par le gestionnaire")]
    Reserved,
    /// Le serveur a refusé la requête.
    #[error("refusé par le serveur : {0:?}")]
    Rejected(ErrorCode),
}

/// Réponse attendue à une requête envoyée par
/// [`ServerManager::submit`](super::ServerManager::submit) : se résout à
/// l'`ack` ou au refus du serveur, sans retenir le gestionnaire.
#[derive(Debug)]
pub struct PendingRequest(pub(crate) oneshot::Receiver<Result<(), RequestError>>);

impl Future for PendingRequest {
    type Output = Result<(), RequestError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0)
            .poll(cx)
            .map(|answer| answer.unwrap_or(Err(RequestError::Interrupted)))
    }
}

/// Trame reçue sur le canal vocal actif, avec son serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerFrame {
    /// Serveur d'où vient la trame.
    pub server: ServerId,
    /// Trame d'un autre participant, identifié par son `UserId`.
    pub frame: IncomingFrame,
}

/// Envoi des trames Opus encodées vers le canal vocal actif, quel que soit
/// son serveur. Clonable, ne bloque jamais : sans canal actif, la trame
/// est perdue, comme le serait de l'audio en direct.
#[derive(Debug, Clone)]
pub struct VoiceSender {
    frames: broadcast::Sender<OutgoingFrame>,
}

impl VoiceSender {
    pub(crate) fn new(frames: broadcast::Sender<OutgoingFrame>) -> Self {
        Self { frames }
    }

    /// Envoie une trame au canal vocal actif.
    pub fn send(&self, frame: OutgoingFrame) {
        // Aucun serveur à l'écoute : rien à faire.
        let _ = self.frames.send(frame);
    }
}

/// Canaux des trames vocales, à brancher sur la chaîne audio.
#[derive(Debug)]
pub struct VoiceIo {
    /// Trames à émettre.
    pub outgoing: VoiceSender,
    /// Trames reçues des autres participants du canal actif.
    pub incoming: mpsc::Receiver<ServerFrame>,
}
