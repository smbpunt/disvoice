//! Connexion à un serveur, tenue par une tâche : connexion, reconnexion
//! automatique (F08) et retour dans le dernier canal vocal. La tâche reçoit
//! ses ordres du gestionnaire et lui rend ses événements par messages.

mod online;
mod route;
mod voice;

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, ClientMessage, SelfVoice, ServerAccess, ServerMessage, ServerPassword,
};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use super::backoff::{Jitter, ReconnectPolicy};
use super::events::{RequestError, ServerFrame, ServerId, VoiceStatus};
use super::policy::{ConnectionStatus, Decision, Interruption, StopReason, decide};
use crate::connection::{ConnectError, ConnectRequest, Connection, Welcome, connect_pinned};
use crate::fingerprint::Fingerprint;
use crate::identity::Identity;
use crate::voice::OutgoingFrame;

/// Surveillance d'une connexion silencieuse (réseau coupé sans fermeture).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keepalive {
    /// Intervalle entre deux pings WebSocket.
    pub interval: Duration,
    /// Silence du serveur au-delà duquel la connexion est jugée perdue.
    pub timeout: Duration,
}

impl Default for Keepalive {
    /// Un ping toutes les 10 s, coupure après 30 s de silence.
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(10),
            timeout: Duration::from_secs(30),
        }
    }
}

/// Ordre du gestionnaire à une connexion.
pub(crate) enum LinkCommand {
    /// Rejoindre ce canal vocal (et y revenir après une coupure).
    JoinVoice(ChannelId),
    /// Quitter le vocal.
    LeaveVoice,
    /// Envoyer une requête et rendre la réponse du serveur.
    Request {
        message: ClientMessage,
        reply: oneshot::Sender<Result<(), RequestError>>,
    },
    /// Envoyer une offre de la session `screen` et rendre l'identifiant de
    /// sa requête : sa réponse (`ack`, `error`, `sdp_answer`) arrive comme
    /// un événement, pour la chaîne de partage.
    #[cfg(feature = "share")]
    Signal {
        message: ClientMessage,
        sent: oneshot::Sender<Result<disvoice_protocol::RequestId, RequestError>>,
    },
    /// Se déconnecter et arrêter la tâche.
    Stop,
}

/// Événement d'une connexion pour le gestionnaire.
pub(crate) enum LinkEvent {
    Status(ConnectionStatus),
    /// Connexion établie : état complet du serveur, certificat présenté et
    /// adresse locale vers le serveur (pour les sessions WebRTC).
    Welcome {
        welcome: Box<Welcome>,
        fingerprint: Fingerprint,
        #[cfg(feature = "share")]
        local_ip: Option<std::net::IpAddr>,
    },
    Message(ServerMessage),
    Voice(VoiceStatus),
    /// `set_server_password` de ce client accepté (F133) : la connexion
    /// envoie désormais ce mot de passe (`None` : serveur public).
    PasswordSet(Option<ServerPassword>),
}

/// Dépendances communes à toutes les connexions.
#[derive(Clone)]
pub(crate) struct LinkShared {
    pub(crate) identity: Arc<Identity>,
    pub(crate) reconnect: ReconnectPolicy,
    pub(crate) keepalive: Keepalive,
    pub(crate) jitter: Arc<dyn Jitter>,
    pub(crate) events: mpsc::UnboundedSender<(ServerId, LinkEvent)>,
    pub(crate) frames_in: mpsc::Sender<ServerFrame>,
    pub(crate) frames_out: broadcast::Sender<OutgoingFrame>,
    /// Serveur dont le canal vocal est actif (F07) : seul lui émet et rend
    /// des trames.
    pub(crate) active: watch::Receiver<Option<ServerId>>,
    /// Micro et casque choisis (F140), annoncés au serveur.
    pub(crate) self_voice: watch::Receiver<SelfVoice>,
}

/// Accès du gestionnaire à une connexion.
pub(crate) struct LinkHandle {
    commands: mpsc::UnboundedSender<LinkCommand>,
    task: JoinHandle<()>,
}

impl LinkHandle {
    /// Transmet un ordre ; `false` si la tâche est terminée.
    pub(crate) fn send(&self, command: LinkCommand) -> bool {
        self.commands.send(command).is_ok()
    }

    /// Arrête la connexion et attend la fin de la tâche.
    pub(crate) async fn stop(self) {
        let _ = self.commands.send(LinkCommand::Stop);
        if let Err(error) = self.task.await {
            tracing::warn!("arrêt d'une connexion : {error}");
        }
    }
}

/// Démarre la tâche d'une connexion.
pub(crate) fn spawn(
    id: ServerId,
    request: ConnectRequest,
    pinned: Option<Fingerprint>,
    shared: LinkShared,
) -> LinkHandle {
    let (commands, receiver) = mpsc::unbounded_channel();
    let link = Link {
        id,
        request,
        pinned,
        frames_out: shared.frames_out.subscribe(),
        shared,
        commands: receiver,
        desired_voice: None,
    };
    LinkHandle {
        commands,
        task: tokio::spawn(link.run()),
    }
}

/// Suite après un ordre reçu hors connexion.
enum Flow {
    Continue,
    Stop,
}

/// État de la tâche, d'une connexion à l'autre.
struct Link {
    id: ServerId,
    request: ConnectRequest,
    /// Empreinte épinglée : un certificat différent arrête tout.
    pinned: Option<Fingerprint>,
    shared: LinkShared,
    commands: mpsc::UnboundedReceiver<LinkCommand>,
    frames_out: broadcast::Receiver<OutgoingFrame>,
    /// Dernier canal vocal demandé, rejoint après chaque reconnexion (F08).
    desired_voice: Option<ChannelId>,
}

impl Link {
    async fn run(mut self) {
        self.emit(LinkEvent::Status(ConnectionStatus::Connecting));
        let mut attempt = 0;
        loop {
            let interruption = match self.connect().await {
                None => break,
                Some(Ok(connection)) => {
                    attempt = 0;
                    match online::run(&mut self, connection).await {
                        Some(interruption) => interruption,
                        None => break,
                    }
                }
                Some(Err(error)) => Interruption::from(&error),
            };
            match decide(&interruption) {
                Decision::Stop(reason) => return self.stopped(reason),
                Decision::Retry { at_least, cause } => {
                    attempt += 1;
                    let jitter = self.shared.jitter.sample();
                    let retry_in = self.shared.reconnect.delay(attempt, jitter, at_least);
                    let status = ConnectionStatus::Reconnecting {
                        attempt,
                        retry_in,
                        cause,
                    };
                    self.emit(LinkEvent::Status(status));
                    if !self.wait(retry_in).await {
                        break;
                    }
                }
            }
        }
        self.stopped(StopReason::Removed);
    }

    /// Une tentative de connexion ; `None` si l'arrêt est demandé pendant.
    async fn connect(&mut self) -> Option<Result<Connection, ConnectError>> {
        let identity = Arc::clone(&self.shared.identity);
        let request = self.request.clone();
        let pinned = self.pinned;
        let connecting = async move { connect_pinned(&request, &identity, pinned).await };
        tokio::pin!(connecting);
        loop {
            tokio::select! {
                result = &mut connecting => return Some(result),
                command = self.commands.recv() => {
                    if let Flow::Stop = self.offline_command(command) {
                        return None;
                    }
                }
            }
        }
    }

    /// Attend avant le prochain essai ; `false` si l'arrêt est demandé.
    async fn wait(&mut self, delay: Duration) -> bool {
        let sleep = tokio::time::sleep(delay);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                () = &mut sleep => return true,
                command = self.commands.recv() => {
                    if let Flow::Stop = self.offline_command(command) {
                        return false;
                    }
                }
            }
        }
    }

    /// Ordre reçu sans connexion : le canal vocal voulu est retenu pour la
    /// reconnexion, les requêtes sont refusées.
    fn offline_command(&mut self, command: Option<LinkCommand>) -> Flow {
        match command {
            None | Some(LinkCommand::Stop) => return Flow::Stop,
            Some(LinkCommand::JoinVoice(channel)) => self.desired_voice = Some(channel),
            Some(LinkCommand::LeaveVoice) => {
                if self.desired_voice.take().is_some() {
                    self.emit(LinkEvent::Voice(VoiceStatus::Left));
                }
            }
            Some(LinkCommand::Request { reply, .. }) => {
                let _ = reply.send(Err(RequestError::NotConnected));
            }
            #[cfg(feature = "share")]
            Some(LinkCommand::Signal { sent, .. }) => {
                let _ = sent.send(Err(RequestError::NotConnected));
            }
        }
        Flow::Continue
    }

    fn stopped(&mut self, reason: StopReason) {
        self.emit(LinkEvent::Status(ConnectionStatus::Stopped(reason)));
    }

    fn emit(&self, event: LinkEvent) {
        // Gestionnaire fermé : plus personne n'écoute.
        let _ = self.shared.events.send((self.id, event));
    }

    /// Accès du serveur lu à la connexion ou annoncé : un serveur public ne
    /// reçoit plus de mot de passe, ni maintenant ni aux reconnexions
    /// (F132).
    fn follow_access(&mut self, access: ServerAccess) {
        if access == ServerAccess::Public {
            self.request.password = None;
        }
    }

    /// `set_server_password` de ce client accepté (F133) : le nouveau mot
    /// de passe sert aux reconnexions, et le gestionnaire le garde.
    fn password_set(&mut self, password: Option<ServerPassword>) {
        self.request.password = password.clone();
        self.emit(LinkEvent::PasswordSet(password));
    }

    /// Le canal vocal de ce serveur est-il le canal actif (F07) ?
    fn is_active(&self) -> bool {
        *self.shared.active.borrow() == Some(self.id)
    }
}
