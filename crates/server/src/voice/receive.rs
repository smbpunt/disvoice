//! Receive loop, the only one to read the UDP port shared by the
//! `voice` and `screen` sessions: it routes each datagram by (user,
//! session) (`demux`) to the task that owns the session.

use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::MediaSession;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};

use super::demux::{Datagram, Demux, RouteChange};

/// Size of the UDP receive buffer (beyond the usual MTU).
const DATAGRAM_BUFFER: usize = 2048;

/// Queues of the tasks that own the sessions.
pub(super) struct Targets {
    /// Voice task.
    pub(super) voice: mpsc::Sender<Datagram>,
    /// Screen task.
    pub(super) screen: mpsc::Sender<Datagram>,
}

/// Receive loop, the only one to read the UDP port: routes each datagram
/// to the task of its session, without ever waiting for one of them. Routing
/// changes go before the datagrams.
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
                        tracing::debug!("datagram dropped: task {:?} lagging", key.session);
                    }
                }
                Err(error) => tracing::debug!("UDP receive: {error}"),
            },
        }
    }
}
