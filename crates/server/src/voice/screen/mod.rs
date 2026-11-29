//! Relais des partages d'écran (F117, F120, F124, F125), dans sa propre
//! tâche Tokio : la vidéo ne passe jamais par la tâche du vocal et ne
//! retarde donc pas la voix.
//!
//! La tâche possède les sessions `screen` et reçoit leurs datagrammes de
//! la boucle de réception. La tâche du vocal, qui tient les places et les
//! partages annoncés, lui en signale chaque changement (`VoiceEvent`) ;
//! les sessions WebSocket lui passent l'offre SDP et les candidats de leur
//! session `screen`. Les deux arrivent dans la même file, dans l'ordre :
//! un `watch_share` accepté précède toujours l'offre qui le suit.

mod budget;
mod keyframe;
mod peer;
mod relay;
mod sessions;

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ErrorCode, IceCandidateLine, SessionDescription, ShareAudio, UserId, VideoBitrate,
};
use str0m::config::CryptoProvider;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use super::demux::{Datagram, RouteChange};
use super::link::Endpoint;
use super::presence::Participant;
use sessions::Sessions;

/// Attente maximale sans échéance.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Datagrammes déjà arrivés traités d'affilée avant de rendre la main aux
/// commandes et aux échéances.
const DATAGRAM_BATCH: usize = 64;

/// Changement signalé par la tâche du vocal, qui en décide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VoiceEvent {
    /// Cette session WebSocket occupe une place dans le vocal.
    Seated(Participant),
    /// Cet utilisateur a quitté le vocal (départ, déplacement, sortie,
    /// déconnexion) : sa session `screen` se ferme.
    Left(UserId),
    /// Cet utilisateur partage, avec ou sans son.
    ShareStarted(UserId, ShareAudio),
    /// Son partage s'est arrêté.
    ShareStopped(UserId),
    /// Ce spectateur regarde ce partage, à la place du précédent.
    Watch {
        /// Spectateur.
        viewer: UserId,
        /// Partageur regardé.
        sharer: UserId,
    },
    /// Ce spectateur ne regarde plus rien.
    Unwatch(UserId),
}

/// Réponse à une offre : la réponse SDP.
type AnswerReply = oneshot::Sender<Result<SessionDescription, ErrorCode>>;

enum Command {
    Voice(VoiceEvent),
    Offer {
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        reply: AnswerReply,
    },
    Candidate {
        who: Participant,
        candidate: IceCandidateLine,
        reply: oneshot::Sender<Result<(), ErrorCode>>,
    },
    Bitrate(VideoBitrate),
}

/// Accès à la tâche de l'écran.
///
/// File sans borne : la tâche du vocal ne doit jamais attendre l'écran, et
/// chaque session WebSocket n'a qu'une requête en cours à la fois (bornée
/// par sa cadence) : la file ne grossit qu'avec le nombre de sessions.
#[derive(Clone)]
pub(crate) struct ScreenHandle {
    commands: mpsc::UnboundedSender<Command>,
}

impl ScreenHandle {
    /// Signale un changement des places ou des partages, sans attendre.
    pub(crate) fn notify(&self, event: VoiceEvent) {
        // Tâche arrêtée : le serveur s'arrête.
        let _ = self.commands.send(Command::Voice(event));
    }

    /// Offre SDP de la session `screen` de `who` ; rend la réponse.
    pub(crate) async fn offer(
        &self,
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
    ) -> Result<SessionDescription, ErrorCode> {
        let (reply, response) = oneshot::channel();
        let command = Command::Offer {
            who,
            local_ip,
            sdp,
            reply,
        };
        self.commands.send(command).map_err(closed)?;
        response.await.map_err(closed)?
    }

    /// Candidat ICE de la session `screen` de `who`.
    pub(crate) async fn candidate(
        &self,
        who: Participant,
        candidate: IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        let (reply, response) = oneshot::channel();
        let command = Command::Candidate {
            who,
            candidate,
            reply,
        };
        self.commands.send(command).map_err(closed)?;
        response.await.map_err(closed)?
    }

    /// Nouveau plafond de débit d'un partage (F125).
    pub(crate) fn set_bitrate(&self, cap: VideoBitrate) {
        let _ = self.commands.send(Command::Bitrate(cap));
    }
}

/// La tâche de l'écran s'est arrêtée.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("tâche de l'écran arrêtée")]
struct ScreenClosed;

fn closed<E>(_: E) -> ErrorCode {
    crate::net::internal(ScreenClosed)
}

/// Ce que la tâche partage avec le reste du vocal.
pub(crate) struct Setup {
    /// Port UDP, pour l'envoi.
    pub(crate) socket: Arc<UdpSocket>,
    /// Fournisseur cryptographique de DTLS-SRTP.
    pub(crate) crypto: Arc<CryptoProvider>,
    /// Adresse du port UDP annoncée aux clients.
    pub(crate) endpoint: Endpoint,
    /// Plafond de débit d'un partage au démarrage.
    pub(crate) cap: VideoBitrate,
    /// Table de routage de la boucle de réception.
    pub(crate) routes: mpsc::UnboundedSender<RouteChange>,
}

/// Démarre la tâche ; elle s'arrête avec la boucle de réception (fin de
/// `datagrams`).
pub(crate) fn spawn(
    setup: Setup,
    datagrams: mpsc::Receiver<Datagram>,
) -> (ScreenHandle, JoinHandle<()>) {
    let (commands, receiver) = mpsc::unbounded_channel();
    let socket = Arc::clone(&setup.socket);
    let sessions = Sessions::new(setup);
    let task = tokio::spawn(run(socket, datagrams, receiver, sessions));
    (ScreenHandle { commands }, task)
}

async fn run(
    socket: Arc<UdpSocket>,
    mut datagrams: mpsc::Receiver<Datagram>,
    mut commands: mpsc::UnboundedReceiver<Command>,
    mut sessions: Sessions,
) {
    loop {
        let deadline = sessions
            .next_deadline()
            .unwrap_or_else(|| Instant::now() + IDLE_WAKEUP);
        tokio::select! {
            datagram = datagrams.recv() => {
                let Some(datagram) = datagram else { break };
                sessions.receive(&socket, &datagram);
                for _ in 0..DATAGRAM_BATCH {
                    let Ok(datagram) = datagrams.try_recv() else { break };
                    sessions.receive(&socket, &datagram);
                }
            }
            command = commands.recv() => {
                let Some(command) = command else { break };
                execute(&mut sessions, &socket, command);
                sessions.flush(&socket);
            }
            () = tokio::time::sleep_until(deadline.into()) => {
                sessions.tick(&socket, Instant::now());
            }
        }
        sessions.request_keyframes(&socket, Instant::now());
    }
}

fn execute(sessions: &mut Sessions, socket: &UdpSocket, command: Command) {
    let now = Instant::now();
    match command {
        Command::Voice(event) => sessions.on_voice(socket, event, now),
        Command::Offer {
            who,
            local_ip,
            sdp,
            reply,
        } => {
            let _ = reply.send(sessions.offer(who, local_ip, &sdp, now));
        }
        Command::Candidate {
            who,
            candidate,
            reply,
        } => {
            let _ = reply.send(sessions.candidate(who, &candidate));
        }
        Command::Bitrate(cap) => sessions.set_cap(cap, now),
    }
}
