//! Vocal : présence dans les canaux (F12), « qui parle » (F25), relais
//! SFU WebRTC (str0m) sur un seul port UDP, modération vocale (F108 à
//! F111) et partages d'écran annoncés (F118, F120, F124).
//!
//! Une tâche unique possède l'état (présence, sessions WebRTC, routage) et
//! le port UDP. Les sessions WebSocket lui parlent par messages ; elle
//! répond par le registre des sessions (`hub`). Le serveur ne décode jamais
//! l'Opus : il relaie les trames aux autres membres du canal.

mod demux;
mod mutes;
mod orders;
mod peer;
mod presence;
mod relay;
pub(crate) mod requests;
mod sdp;
pub(crate) mod share_requests;
mod shares;
#[cfg(test)]
mod tests;
mod tracks;

use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ChannelId, ErrorCode, IceCandidateLine, SessionDescription, SpeakingState, UserId, VoiceState,
};
use str0m::Input;
use str0m::net::{Protocol, Receive};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::hub::{HubHandle, Scope};
pub(crate) use mutes::{MuteRevision, MuteRevisions};
pub(crate) use orders::{Moderation, ShareOrder, VoiceSnapshot};
use orders::{moderate, share};
pub(crate) use presence::Participant;
use relay::{Notice, Relay};

/// Capacité de la file de commandes du vocal.
const COMMAND_CAPACITY: usize = 1024;

/// Taille du tampon de réception UDP (au-delà de la MTU usuelle).
const DATAGRAM_BUFFER: usize = 2048;

/// Attente maximale sans échéance de session.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Réponse à une requête vocale.
type Reply = oneshot::Sender<Result<(), ErrorCode>>;

enum Command {
    Join {
        who: Participant,
        channel: ChannelId,
        reply: Reply,
    },
    Leave {
        user: UserId,
        reply: Reply,
    },
    Disconnect {
        who: Participant,
    },
    Offer {
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        reply: Reply,
    },
    Answer {
        who: Participant,
        sdp: SessionDescription,
        reply: Reply,
    },
    Candidate {
        who: Participant,
        candidate: IceCandidateLine,
        reply: Reply,
    },
    Speaking {
        who: Participant,
        state: SpeakingState,
        reply: Reply,
    },
    Evict {
        seats: Vec<VoiceState>,
        reply: Reply,
    },
    Snapshot {
        reply: oneshot::Sender<VoiceSnapshot>,
    },
    Moderate {
        order: Moderation,
        reply: Reply,
    },
    Share {
        order: ShareOrder,
        reply: Reply,
    },
    SeatOf {
        who: Participant,
        reply: oneshot::Sender<Option<ChannelId>>,
    },
}

/// La tâche du vocal s'est arrêtée.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("tâche du vocal arrêtée")]
pub(crate) struct VoiceClosed;

/// Accès à la tâche du vocal, clonable entre les sessions.
#[derive(Clone)]
pub(crate) struct VoiceHandle {
    commands: mpsc::Sender<Command>,
}

impl VoiceHandle {
    /// `who` rejoint le canal vocal `channel` (déjà vérifié) ; il quitte
    /// le précédent. `voice_joined` (et `voice_left`) diffusés.
    pub(crate) async fn join(&self, who: Participant, channel: ChannelId) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Join {
            who,
            channel,
            reply,
        })
        .await
    }

    /// `user` quitte le vocal, quelle que soit sa session : requête
    /// `leave_voice`, ou `join_voice` vers un canal supprimé entre-temps.
    /// (L'expulsion et le bannissement passent par `disconnect`, en fin de
    /// session.)
    pub(crate) async fn leave(&self, user: UserId) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Leave { user, reply }).await
    }

    /// Fin d'une session : l'utilisateur quitte le vocal si sa place
    /// appartient à cette session.
    pub(crate) async fn disconnect(&self, who: Participant) -> Result<(), VoiceClosed> {
        let command = Command::Disconnect { who };
        self.commands.send(command).await.map_err(|_| VoiceClosed)
    }

    /// Libère ces places (canal supprimé, devenu réservé, rôle perdu) :
    /// leurs occupants quittent le canal (`voice_left`). La réponse arrive
    /// une fois les départs remis au registre, avant toute diffusion
    /// ultérieure de l'appelant.
    pub(crate) async fn evict(&self, seats: Vec<VoiceState>) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Evict { seats, reply }).await
    }

    /// Offre SDP du client ; `local_ip` est l'adresse du serveur vue par lui.
    pub(crate) async fn offer(
        &self,
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Offer {
            who,
            local_ip,
            sdp,
            reply,
        })
        .await
    }

    /// Réponse SDP du client à une renégociation.
    pub(crate) async fn answer(
        &self,
        who: Participant,
        sdp: SessionDescription,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Answer { who, sdp, reply })
            .await
    }

    /// Candidat ICE du client.
    pub(crate) async fn candidate(
        &self,
        who: Participant,
        candidate: IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Candidate {
            who,
            candidate,
            reply,
        })
        .await
    }

    /// Début ou fin de parole (F25).
    pub(crate) async fn speaking(
        &self,
        who: Participant,
        state: SpeakingState,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Speaking { who, state, reply })
            .await
    }

    /// Présences et partages actuels, pour `welcome`.
    pub(crate) async fn snapshot(&self) -> Result<VoiceSnapshot, VoiceClosed> {
        let (reply, response) = oneshot::channel();
        let command = Command::Snapshot { reply };
        self.commands.send(command).await.map_err(|_| VoiceClosed)?;
        response.await.map_err(|_| VoiceClosed)
    }

    /// Présences actuelles.
    pub(crate) async fn states(&self) -> Result<Vec<VoiceState>, VoiceClosed> {
        Ok(self.snapshot().await?.states)
    }

    /// Canal vocal de la session de `who`, s'il y est.
    pub(crate) async fn seat_of(&self, who: Participant) -> Result<Option<ChannelId>, ErrorCode> {
        let (reply, response) = oneshot::channel();
        let command = Command::SeatOf { who, reply };
        self.commands
            .send(command)
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))?;
        response
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))
    }

    /// Geste d'un admin, déjà autorisé (F108, F110, F111).
    pub(crate) async fn moderate(&self, order: Moderation) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Moderate { order, reply })
            .await
    }

    /// Demande sur les partages, droits déjà vérifiés (F118, F120, F124).
    pub(crate) async fn share(&self, order: ShareOrder) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Share { order, reply }).await
    }

    async fn request(&self, command: impl FnOnce(Reply) -> Command) -> Result<(), ErrorCode> {
        let (reply, response) = oneshot::channel();
        self.commands
            .send(command(reply))
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))?;
        response
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))?
    }
}

/// Tâche du vocal démarrée : de quoi l'arrêter et attendre qu'elle ait
/// libéré le port UDP. L'abandonner arrête aussi la tâche, comme la boucle
/// d'écoute quand on abandonne le serveur.
pub(crate) struct VoiceTask {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl VoiceTask {
    /// Arrête la tâche (les sessions WebRTC restantes sont abandonnées) et
    /// attend la fermeture du port UDP.
    pub(crate) async fn stop(self) {
        // La tâche a pu s'arrêter d'elle-même.
        let _ = self.stop.send(());
        if let Err(error) = self.task.await {
            tracing::warn!("arrêt de la tâche du vocal : {error}");
        }
    }
}

/// Démarre la tâche du vocal sur le port UDP déjà ouvert. `announced` est
/// l'adresse publique à annoncer aux clients, s'il y en a une (NAT, Docker) ;
/// `muted` : les coupures conservées en base (F109).
pub(crate) fn spawn(
    socket: UdpSocket,
    announced: Option<SocketAddr>,
    hub: HubHandle,
    muted: HashSet<UserId>,
) -> std::io::Result<(VoiceHandle, VoiceTask)> {
    let local = socket.local_addr()?;
    let crypto = Arc::new(str0m::crypto::from_feature_flags());
    let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
    let (stop, stopped) = oneshot::channel();
    let relay = Relay::new(crypto, local, announced, muted);
    let task = tokio::spawn(run(socket, local, receiver, stopped, relay, hub));
    Ok((VoiceHandle { commands }, VoiceTask { stop, task }))
}

async fn run(
    socket: UdpSocket,
    local: SocketAddr,
    mut commands: mpsc::Receiver<Command>,
    mut stopped: oneshot::Receiver<()>,
    mut relay: Relay,
    hub: HubHandle,
) {
    let mut buffer = vec![0u8; DATAGRAM_BUFFER];
    loop {
        let deadline = relay
            .next_deadline()
            .unwrap_or_else(|| Instant::now() + IDLE_WAKEUP);
        let mut answered = None;
        tokio::select! {
            _ = &mut stopped => break,
            received = socket.recv_from(&mut buffer) => match received {
                Ok((length, source)) => {
                    if let Ok(receive) = Receive::new(Protocol::Udp, source, local, &buffer[..length]) {
                        relay.receive(&socket, Input::Receive(Instant::now(), receive));
                    }
                }
                Err(error) => tracing::debug!("réception UDP : {error}"),
            },
            command = commands.recv() => {
                let Some(command) = command else { break };
                answered = execute(&mut relay, command);
                relay.flush(&socket);
            }
            () = tokio::time::sleep_until(deadline.into()) => relay.tick(&socket, Instant::now()),
        }
        deliver(&hub, relay.take_notices()).await;
        // La réponse part après les messages qu'elle a provoqués.
        if let Some((reply, result)) = answered {
            let _ = reply.send(result);
        }
    }
}

/// Exécute une commande ; rend la réponse à envoyer une fois les messages
/// de signalisation transmis.
fn execute(relay: &mut Relay, command: Command) -> Option<(Reply, Result<(), ErrorCode>)> {
    let now = Instant::now();
    match command {
        Command::Join {
            who,
            channel,
            reply,
        } => {
            relay.join(who, channel);
            Some((reply, Ok(())))
        }
        Command::Leave { user, reply } => {
            relay.leave(user);
            Some((reply, Ok(())))
        }
        Command::Disconnect { who } => {
            relay.disconnect(who);
            None
        }
        Command::Offer {
            who,
            local_ip,
            sdp,
            reply,
        } => Some((reply, relay.offer(who, local_ip, &sdp, now))),
        Command::Answer { who, sdp, reply } => Some((reply, relay.answer(who, &sdp))),
        Command::Candidate {
            who,
            candidate,
            reply,
        } => Some((reply, relay.candidate(who, &candidate))),
        Command::Speaking { who, state, reply } => Some((reply, relay.speaking(who, state))),
        Command::Evict { seats, reply } => {
            relay.evict(&seats);
            Some((reply, Ok(())))
        }
        Command::Snapshot { reply } => {
            let _ = reply.send(relay.snapshot());
            None
        }
        Command::Moderate { order, reply } => Some((reply, moderate(relay, order))),
        Command::Share { order, reply } => Some((reply, share(relay, order))),
        Command::SeatOf { who, reply } => {
            let _ = reply.send(relay.seat_channel(who));
            None
        }
    }
}

/// Transmet les messages de signalisation au registre des sessions.
async fn deliver(hub: &HubHandle, notices: Vec<Notice>) {
    for notice in notices {
        let sent = match notice {
            Notice::Channel(channel, message) => {
                hub.broadcast(Scope::Channel(channel), message).await
            }
            Notice::To(user, message) => hub.send_to(user, message).await,
            Notice::Everyone(message) => hub.broadcast(Scope::Everyone, message).await,
            Notice::GuestEntered(user, channel) => hub.enter_guest(user, channel).await,
            Notice::GuestLeft(user, channel) => hub.leave_guest(user, channel).await,
        };
        if sent.is_err() {
            tracing::warn!("registre des sessions arrêté : signalisation vocale perdue");
            return;
        }
    }
}
