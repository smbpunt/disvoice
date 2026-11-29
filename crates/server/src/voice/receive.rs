//! Boucle de réception, seule à lire le port UDP partagé par les sessions
//! `voice` et `screen` : elle route chaque datagramme par (utilisateur,
//! session) (`demux`) vers la tâche qui possède la session.

use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::MediaSession;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};

use super::demux::{Datagram, Demux, RouteChange};

/// Taille du tampon de réception UDP (au-delà de la MTU usuelle).
const DATAGRAM_BUFFER: usize = 2048;

/// Files des tâches qui possèdent les sessions.
pub(super) struct Targets {
    /// Tâche du vocal.
    pub(super) voice: mpsc::Sender<Datagram>,
    /// Tâche de l'écran.
    pub(super) screen: mpsc::Sender<Datagram>,
}

/// Boucle de réception, seule à lire le port UDP : route chaque datagramme
/// vers la tâche de sa session, sans jamais attendre l'une d'elles. Les
/// changements de routage passent avant les datagrammes.
pub(super) async fn run(
    socket: Arc<UdpSocket>,
    mut route_changes: mpsc::UnboundedReceiver<RouteChange>,
    targets: Targets,
    mut stopped: oneshot::Receiver<()>,
) {
    let mut demux = Demux::default();
    let mut buffer = vec![0u8; DATAGRAM_BUFFER];
    loop {
        tokio::select! {
            biased;
            _ = &mut stopped => break,
            change = route_changes.recv() => match change {
                Some(change) => demux.apply(change),
                None => break,
            },
            received = socket.recv_from(&mut buffer) => match received {
                Ok((length, source)) => {
                    let data = &buffer[..length];
                    let Some(key) = demux.route(source, data) else { continue };
                    let target = match key.session {
                        MediaSession::Voice => &targets.voice,
                        MediaSession::Screen => &targets.screen,
                    };
                    let datagram = Datagram {
                        user: key.user,
                        at: Instant::now(),
                        source,
                        data: data.to_vec(),
                    };
                    if target.try_send(datagram).is_err() {
                        tracing::debug!("datagramme jeté : tâche {:?} en retard", key.session);
                    }
                }
                Err(error) => tracing::debug!("réception UDP : {error}"),
            },
        }
    }
}
