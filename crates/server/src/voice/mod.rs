//! Vocal : présence dans les canaux (F12), « qui parle » (F25), relais
//! SFU WebRTC (str0m) sur un seul port UDP, modération vocale (F108 à
//! F111), partages d'écran (F117 à F125).
//!
//! Trois tâches se partagent le port UDP :
//! - la boucle de réception, seule à lire le port : elle route chaque
//!   datagramme par (utilisateur, session) (`demux`) vers la tâche qui
//!   possède la session ;
//! - la tâche du vocal possède l'état (présence, partages annoncés,
//!   sessions `voice`). Les sessions WebSocket lui parlent par messages ;
//!   elle répond par le registre des sessions (`hub`) et tient la tâche de
//!   l'écran informée des places et des partages ;
//! - la tâche de l'écran (`screen`) possède les sessions `screen` et relaie
//!   les partages : la vidéo ne passe jamais par la tâche du vocal, et ne
//!   retarde donc pas la voix.
//!
//! Le serveur ne décode jamais rien : il relaie les trames.

mod demux;
mod handle;
mod link;
mod mutes;
mod orders;
mod peer;
mod presence;
mod receive;
mod relay;
pub(crate) mod requests;
mod screen;
mod sdp;
pub(crate) mod share_requests;
mod shares;
#[cfg(test)]
mod tests;
mod tracks;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{ErrorCode, UserId, VideoBitrate};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

use crate::hub::{HubHandle, Scope};
use demux::Datagram;
pub(crate) use handle::VoiceHandle;
use handle::{Command, Reply};
use link::Endpoint;

use crate::announce::Announced;
pub(crate) use mutes::{MuteRevision, MuteRevisions};
pub(crate) use orders::{Moderation, ShareOrder, VoiceSnapshot};
use orders::{moderate, share};
pub(crate) use presence::Participant;
use relay::{Notice, Relay};

/// Capacité de la file de commandes du vocal.
const COMMAND_CAPACITY: usize = 1024;

/// Attente maximale sans échéance de session.
const IDLE_WAKEUP: Duration = Duration::from_secs(1);

/// Datagrammes en attente vers chaque tâche ; au-delà, la boucle de
/// réception jette le datagramme plutôt que de se bloquer.
const DATAGRAM_QUEUE: usize = 4096;

/// Datagrammes déjà arrivés traités d'affilée avant de rendre la main aux
/// commandes et aux échéances.
const DATAGRAM_BATCH: usize = 64;

/// Tâches du vocal démarrées : de quoi les arrêter et attendre qu'elles
/// aient libéré le port UDP. L'abandonner arrête aussi les tâches, comme la
/// boucle d'écoute quand on abandonne le serveur.
pub(crate) struct VoiceTask {
    stop: oneshot::Sender<()>,
    tasks: [JoinHandle<()>; 3],
}

impl VoiceTask {
    /// Arrête la boucle de réception, ce qui arrête les tâches du vocal et
    /// de l'écran (les sessions WebRTC restantes sont abandonnées), et
    /// attend la fermeture du port UDP.
    pub(crate) async fn stop(self) {
        // La boucle a pu s'arrêter d'elle-même.
        let _ = self.stop.send(());
        for task in self.tasks {
            if let Err(error) = task.await {
                tracing::warn!("arrêt d'une tâche du vocal : {error}");
            }
        }
    }
}

/// Démarre les tâches du vocal sur le port UDP déjà ouvert. `announced`
/// est l'adresse publique à annoncer aux clients, tenue à jour (NAT,
/// Docker) ; `muted` : les coupures conservées en base (F109) ;
/// `share_cap` : le plafond de débit d'un partage (F125).
pub(crate) fn spawn(
    socket: UdpSocket,
    announced: Announced,
    hub: HubHandle,
    muted: HashSet<UserId>,
    share_cap: VideoBitrate,
) -> std::io::Result<(VoiceHandle, VoiceTask)> {
    let endpoint = Endpoint::new(socket.local_addr()?, announced);
    let socket = Arc::new(socket);
    let crypto = Arc::new(str0m::crypto::from_feature_flags());
    let (routes, route_changes) = mpsc::unbounded_channel();
    let (voice_datagrams, voice_inbox) = mpsc::channel(DATAGRAM_QUEUE);
    let (screen_datagrams, screen_inbox) = mpsc::channel(DATAGRAM_QUEUE);
    let screen_setup = screen::Setup {
        socket: Arc::clone(&socket),
        crypto: Arc::clone(&crypto),
        endpoint: endpoint.clone(),
        cap: share_cap,
        routes: routes.clone(),
    };
    let (screen, screen_task) = screen::spawn(screen_setup, screen_inbox);
    let relay = Relay::new(crypto, endpoint, muted, routes, screen.clone());
    let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
    let voice_task = tokio::spawn(run(Arc::clone(&socket), voice_inbox, receiver, relay, hub));
    let (stop, stopped) = oneshot::channel();
    let targets = receive::Targets {
        voice: voice_datagrams,
        screen: screen_datagrams,
    };
    let receive_task = tokio::spawn(receive::run(socket, route_changes, targets, stopped));
    let task = VoiceTask {
        stop,
        tasks: [receive_task, voice_task, screen_task],
    };
    Ok((VoiceHandle { commands, screen }, task))
}

async fn run(
    socket: Arc<UdpSocket>,
    mut datagrams: mpsc::Receiver<Datagram>,
    mut commands: mpsc::Receiver<Command>,
    mut relay: Relay,
    hub: HubHandle,
) {
    loop {
        let deadline = relay
            .next_deadline()
            .unwrap_or_else(|| Instant::now() + IDLE_WAKEUP);
        let mut answered = None;
        tokio::select! {
            datagram = datagrams.recv() => {
                // Boucle de réception arrêtée : fin de la tâche.
                let Some(datagram) = datagram else { break };
                relay.receive(&socket, datagram);
                for _ in 0..DATAGRAM_BATCH {
                    let Ok(datagram) = datagrams.try_recv() else { break };
                    relay.receive(&socket, datagram);
                }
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
