//! Session `screen` du client (F117, F120, F122) : second `Rtc` str0m, sur
//! sa propre socket UDP (le serveur route le premier STUN d'une adresse par
//! son `ufrag`, une socket par session), dans sa propre tâche. Elle porte le
//! partage émis (vidéo H.264 108 et son RTX 109, son Opus stéréo) et celui
//! qu'on regarde (une piste vidéo et une piste audio de réception, fixes :
//! le serveur en change la source sans renégocier).
//!
//! Toutes les offres viennent du client (`docs/PROTOCOL.md`, « Session
//! `screen` ») : une piste ajoutée pendant qu'une offre attend sa réponse
//! part dans l'offre suivante, rendue avec cette réponse.
//!
//! Les décisions (image clé demandée, image à décoder) viennent de
//! [`crate::media::share`] ; la tâche ne fait que les appliquer. Le fil
//! d'encodage et le fil de décodage ne l'attendent jamais : ils lui passent
//! des commandes sans attente, et elle leur répond par des atomiques et une
//! file bornée.

use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use super::{IncomingFrame, OutgoingFrame, VoiceError};
use crate::media::EncodedFrame;

mod tracks;
mod transport;

pub(crate) use tracks::ScreenTracks;
use transport::Transport;

/// Commandes en attente : une seconde d'images et de son.
const COMMAND_CAPACITY: usize = 128;

/// Ce que la session dit au fil d'encodage, sans verrou.
#[derive(Debug, Default)]
pub(crate) struct SenderSignals {
    /// Session établie : avant, une image serait perdue.
    pub(crate) connected: AtomicBool,
    /// Le serveur demande une image clé ; remis à zéro par le lecteur.
    pub(crate) keyframe: AtomicBool,
    /// Bande passante montante estimée, en kbit/s ; 0 : pas d'estimation.
    pub(crate) estimate_kbps: AtomicU32,
}

/// Image reçue, à décoder.
#[derive(Debug)]
pub(crate) struct ReceivedVideo {
    pub(crate) data: Arc<[u8]>,
    /// Horodatage RTP, ramené en durée.
    pub(crate) timestamp: Duration,
}

/// Où va ce que l'on reçoit du partage regardé.
#[derive(Debug)]
pub(crate) struct ViewerRoutes {
    /// File du fil de décodage ; pleine, l'image est perdue.
    pub(crate) video: std::sync::mpsc::SyncSender<ReceivedVideo>,
    /// Son du partage, vers le moteur audio.
    pub(crate) audio: mpsc::Sender<IncomingFrame>,
}

/// Commande passée à la tâche.
enum Command {
    /// Réponse du serveur à l'offre en cours ; rend l'offre suivante s'il
    /// reste des pistes à ajouter.
    Answer(String, oneshot::Sender<Result<Option<String>, VoiceError>>),
    /// Pistes voulues ; rend une offre s'il faut renégocier maintenant.
    Want(
        ScreenTracks,
        oneshot::Sender<Result<Option<String>, VoiceError>>,
    ),
    /// Image encodée à envoyer.
    Video(EncodedFrame),
    /// Trame Opus stéréo du son du partage.
    Audio(OutgoingFrame),
    /// Partage émis : signaux du fil d'encodage, ou fin du partage.
    Sender(Option<Arc<SenderSignals>>),
    /// Routes du spectateur (fil de décodage, moteur audio).
    Viewer(Option<ViewerRoutes>),
    /// Partageur regardé, ou plus rien.
    Watch(Option<disvoice_protocol::UserId>),
    /// Le fil de décodage n'a pas pu décoder une image.
    DecodeFailed,
}

/// Envoi de média vers la session, utilisable depuis un fil quelconque et
/// sans attendre : une commande qui ne trouve pas de place est perdue,
/// comme un paquet en retard.
#[derive(Debug, Clone)]
pub(crate) struct ScreenOutlet {
    commands: mpsc::Sender<Command>,
}

impl ScreenOutlet {
    /// Image encodée ; `false` si elle est perdue.
    pub(crate) fn video(&self, frame: EncodedFrame) -> bool {
        self.commands.try_send(Command::Video(frame)).is_ok()
    }

    /// Trame du son du partage ; `false` si elle est perdue.
    pub(crate) fn audio(&self, frame: OutgoingFrame) -> bool {
        self.commands.try_send(Command::Audio(frame)).is_ok()
    }

    /// Une image n'a pas pu être décodée.
    pub(crate) fn decode_failed(&self) {
        let _ = self.commands.try_send(Command::DecodeFailed);
    }

    /// La session est-elle fermée ?
    pub(crate) fn is_closed(&self) -> bool {
        self.commands.is_closed()
    }
}

impl std::fmt::Debug for Command {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Command")
    }
}

/// Session `screen` ouverte vers le relais d'écran du serveur.
pub(crate) struct ScreenSession {
    commands: mpsc::Sender<Command>,
    connected: watch::Receiver<bool>,
    task: JoinHandle<()>,
}

impl ScreenSession {
    /// Prépare la session sur `local_ip` (adresse locale vers le serveur),
    /// sans piste : la première offre vient avec la première piste voulue
    /// ([`Self::want`]).
    pub(crate) async fn start(local_ip: IpAddr) -> Result<Self, VoiceError> {
        let socket = UdpSocket::bind((local_ip, 0)).await?;
        let (connected_tx, connected) = watch::channel(false);
        let transport = Transport::new(socket, connected_tx)?;
        let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
        let task = tokio::spawn(transport.run(receiver));
        Ok(Self {
            commands,
            connected,
            task,
        })
    }

    /// Réponse du serveur ; rend l'offre suivante s'il reste des pistes à
    /// ajouter.
    pub(crate) async fn accept_answer(&self, sdp: String) -> Result<Option<String>, VoiceError> {
        let (reply, done) = oneshot::channel();
        self.command(Command::Answer(sdp, reply)).await?;
        done.await.map_err(|_| VoiceError::Closed)?
    }

    /// Ajoute ces pistes si elles manquent ; rend l'offre à envoyer, ou
    /// `None` si rien ne manque ou si une offre attend déjà sa réponse.
    pub(crate) async fn want(&self, tracks: ScreenTracks) -> Result<Option<String>, VoiceError> {
        let (reply, done) = oneshot::channel();
        self.command(Command::Want(tracks, reply)).await?;
        done.await.map_err(|_| VoiceError::Closed)?
    }

    /// Branche (ou débranche) le fil d'encodage.
    pub(crate) async fn set_sender(
        &self,
        signals: Option<Arc<SenderSignals>>,
    ) -> Result<(), VoiceError> {
        self.command(Command::Sender(signals)).await
    }

    /// Branche (ou débranche) le fil de décodage et le moteur audio.
    pub(crate) async fn set_viewer(&self, routes: Option<ViewerRoutes>) -> Result<(), VoiceError> {
        self.command(Command::Viewer(routes)).await
    }

    /// Partage regardé : rien n'est décodé avant sa prochaine image clé.
    pub(crate) async fn watch(
        &self,
        sharer: Option<disvoice_protocol::UserId>,
    ) -> Result<(), VoiceError> {
        self.command(Command::Watch(sharer)).await
    }

    /// Envoi de média sans attente.
    pub(crate) fn outlet(&self) -> ScreenOutlet {
        ScreenOutlet {
            commands: self.commands.clone(),
        }
    }

    /// Suivi de l'état de la session : `true` une fois établie.
    pub(crate) fn connection_state(&self) -> watch::Receiver<bool> {
        self.connected.clone()
    }

    /// Ferme la session (fin DTLS envoyée au serveur).
    pub(crate) async fn close(self) {
        drop(self.commands);
        if let Err(error) = self.task.await {
            tracing::warn!("arrêt de la session « écran » : {error}");
        }
    }

    async fn command(&self, command: Command) -> Result<(), VoiceError> {
        self.commands
            .send(command)
            .await
            .map_err(|_| VoiceError::Closed)
    }
}
