//! Transport vocal du client : session WebRTC (str0m) vers le relais du
//! serveur, indépendante de la carte son. On lui donne des trames Opus déjà
//! encodées (48 kHz, 20 ms) ; elle rend celles des autres participants,
//! identifiées par leur locuteur. La chaîne audio (capture, Opus, lecture)
//! se branche au-dessus.
//!
//! La signalisation passe par la [`Connection`] : l'application lit les
//! messages du serveur et donne chacun à [`VoiceSession::handle_server_message`],
//! qui rend éventuellement une réponse à renvoyer.

#[cfg(feature = "share")]
pub(crate) mod screen_transport;
mod signal;
mod transport;

use std::net::IpAddr;
use std::sync::Arc;

use disvoice_protocol::{
    ChannelId, ClientMessage, MediaSession, SelfVoice, ServerMessage, SessionDescription, UserId,
};
use str0m::media::Mid;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::connection::{Connection, ConnectionError};
use signal::VoiceSignal;
use transport::{Command, Transport};

/// Échantillons par trame : 20 ms à 48 kHz.
pub const SAMPLES_PER_FRAME: u64 = 960;

/// Trames reçues en attente de lecture, par session (une seconde de cinq
/// locuteurs).
const INCOMING_CAPACITY: usize = 256;

/// Trames à envoyer en attente.
const OUTGOING_CAPACITY: usize = 64;

/// Trame Opus encodée à envoyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutgoingFrame {
    /// Numéro de la trame de 20 ms depuis le début de l'émission ; un saut
    /// de numéro correspond à un silence (activation vocale).
    pub sequence: u64,
    /// Paquet Opus.
    pub payload: Vec<u8>,
}

/// Trame Opus reçue d'un autre participant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingFrame {
    /// Locuteur.
    pub user_id: UserId,
    /// Horodatage RTP, en échantillons à 48 kHz.
    pub rtp_time: u64,
    /// Paquet Opus, tel qu'envoyé par le locuteur.
    pub payload: Arc<[u8]>,
}

/// Erreur du transport vocal.
#[derive(Debug, thiserror::Error)]
pub enum VoiceError {
    /// Port UDP.
    #[error("réseau : {0}")]
    Io(#[from] std::io::Error),
    /// Description SDP refusée ou illisible.
    #[error("SDP : {0}")]
    Sdp(String),
    /// Erreur WebRTC.
    #[error("WebRTC : {0}")]
    Rtc(String),
    /// La session vocale est fermée.
    #[error("session vocale fermée")]
    Closed,
    /// La file d'envoi est pleine : la trame est perdue.
    #[error("file d'envoi pleine")]
    Busy,
    /// Signalisation sur le WebSocket.
    #[error(transparent)]
    Connection(#[from] ConnectionError),
}

impl VoiceError {
    /// Description SDP refusée ou illisible.
    pub(crate) fn sdp(error: impl std::fmt::Display) -> Self {
        Self::Sdp(error.to_string())
    }
}

/// Session vocale ouverte vers le relais d'un serveur.
pub struct VoiceSession {
    commands: mpsc::Sender<Command>,
    frames: mpsc::Receiver<IncomingFrame>,
    connected: watch::Receiver<bool>,
    task: JoinHandle<()>,
}

impl VoiceSession {
    /// Rejoint le canal vocal `channel` et ouvre la session WebRTC : envoie
    /// `join_voice` puis l'offre SDP. La suite de la signalisation arrive
    /// par [`Connection::next_message`] et passe par
    /// [`Self::handle_server_message`].
    ///
    /// Le serveur ferme la session WebRTC à chaque `join_voice` (même vers
    /// le même canal) : changer de canal, c'est fermer cette session et en
    /// rouvrir une avec `join`.
    pub async fn join(connection: &mut Connection, channel: ChannelId) -> Result<Self, VoiceError> {
        let local_ip = connection.local_addr()?.ip();
        connection
            .send(ClientMessage::JoinVoice {
                channel_id: channel,
                // Sans boutons micro ni casque (outil en ligne de commande,
                // test de charge, tests du serveur) : toujours ouverts. Le
                // client graphique passe par le gestionnaire de serveurs,
                // qui envoie l'état choisi (F140).
                self_voice: SelfVoice::Open,
            })
            .await?;
        let (session, offer) = Self::start(local_ip).await?;
        connection.send(offer).await?;
        Ok(session)
    }

    /// Ouvre une session WebRTC sur `local_ip` (adresse locale vers le
    /// serveur) ; rend l'offre `sdp_offer` à envoyer.
    pub async fn start(local_ip: IpAddr) -> Result<(Self, ClientMessage), VoiceError> {
        let socket = UdpSocket::bind((local_ip, 0)).await?;
        let crypto = Arc::new(str0m::crypto::from_feature_flags());
        let (frames_tx, frames) = mpsc::channel(INCOMING_CAPACITY);
        let (connected_tx, connected) = watch::channel(false);
        let (transport, offer) = Transport::new(crypto, socket, frames_tx, connected_tx)?;
        let sdp = SessionDescription::new(offer).map_err(VoiceError::sdp)?;
        let (commands, receiver) = mpsc::channel(OUTGOING_CAPACITY);
        let task = tokio::spawn(transport.run(receiver));
        let session = Self {
            commands,
            frames,
            connected,
            task,
        };
        let offer = ClientMessage::SdpOffer {
            session: MediaSession::Voice,
            sdp,
        };
        Ok((session, offer))
    }

    /// Traite un message du serveur s'il concerne le transport vocal ;
    /// rend la réponse à envoyer au serveur, le cas échéant.
    pub async fn handle_server_message(
        &self,
        message: &ServerMessage,
    ) -> Result<Option<ClientMessage>, VoiceError> {
        let Some(signal) = VoiceSignal::from_message(message) else {
            return Ok(None);
        };
        match signal {
            VoiceSignal::Answer(sdp) => {
                let (reply, done) = oneshot::channel();
                self.command(Command::Answer(sdp.into_inner(), reply))
                    .await?;
                done.await.map_err(|_| VoiceError::Closed)??;
                Ok(None)
            }
            VoiceSignal::Offer(sdp) => {
                let (reply, done) = oneshot::channel();
                self.command(Command::Offer(sdp.into_inner(), reply))
                    .await?;
                let answer = done.await.map_err(|_| VoiceError::Closed)??;
                let sdp = SessionDescription::new(answer).map_err(VoiceError::sdp)?;
                Ok(Some(ClientMessage::SdpAnswer {
                    session: MediaSession::Voice,
                    sdp,
                }))
            }
            VoiceSignal::Track(user, mid) => {
                self.command(Command::Track(user, Mid::from(mid.as_str())))
                    .await?;
                Ok(None)
            }
            VoiceSignal::Candidate(line) => {
                self.command(Command::Candidate(line.into_inner())).await?;
                Ok(None)
            }
        }
    }

    /// Attend que la session soit établie (ICE et DTLS) ; les trames
    /// envoyées avant sont perdues.
    pub async fn connected(&mut self) -> Result<(), VoiceError> {
        self.connected
            .wait_for(|connected| *connected)
            .await
            .map(|_| ())
            .map_err(|_| VoiceError::Closed)
    }

    /// Suivi de l'état de la session : `true` une fois établie, `false`
    /// avant et après sa fermeture.
    pub fn connection_state(&self) -> watch::Receiver<bool> {
        self.connected.clone()
    }

    /// Envoie une trame Opus sans attendre ; si la file est pleine, la
    /// trame est perdue (`Busy`), comme le serait un paquet audio en retard.
    pub fn send_frame(&self, frame: OutgoingFrame) -> Result<(), VoiceError> {
        self.commands
            .try_send(Command::Frame(frame))
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => VoiceError::Busy,
                mpsc::error::TrySendError::Closed(_) => VoiceError::Closed,
            })
    }

    /// Prochaine trame reçue d'un autre participant ; `None` quand la
    /// session est fermée.
    pub async fn next_frame(&mut self) -> Option<IncomingFrame> {
        self.frames.recv().await
    }

    /// Ferme la session WebRTC (sans quitter le canal : envoyer
    /// `leave_voice` pour cela).
    pub async fn close(self) {
        drop(self.commands);
        if let Err(error) = self.task.await {
            tracing::warn!("arrêt du transport vocal : {error}");
        }
    }

    async fn command(&self, command: Command) -> Result<(), VoiceError> {
        self.commands
            .send(command)
            .await
            .map_err(|_| VoiceError::Closed)
    }
}
