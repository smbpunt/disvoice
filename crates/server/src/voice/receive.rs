//! Receive loop, the only one to read the UDP port shared by the
//! `voice` and `screen` sessions: it routes each datagram by (user,
//! session) (`demux`) to the task that owns the session.

use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::MediaSession;
use socket2::SockRef;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};

use super::demux::{Datagram, Demux, RouteChange};
use super::screen::ScreenInboxes;

/// Size of the UDP receive buffer (beyond the usual MTU).
const DATAGRAM_BUFFER: usize = 2048;

/// Room asked of the system for the datagrams not read yet: a burst of
/// pictures waits there without pushing the voice out. Linux grants less
/// (`net.core.rmem_max`), and that was enough in the measures of T164.
const SOCKET_BUFFER: usize = 1024 * 1024;

/// Enlarges the receive buffer of the UDP port, never reduces it. A refusal
/// is not an error: the port works with the buffer it has.
pub(super) fn enlarge_buffer(socket: &UdpSocket) {
    let socket = SockRef::from(socket);
    let enlarged = socket.recv_buffer_size().and_then(|size| {
        if size < SOCKET_BUFFER {
            socket.set_recv_buffer_size(SOCKET_BUFFER)?;
        }
        socket.recv_buffer_size()
    });
    match enlarged {
        Ok(size) => tracing::debug!("UDP receive buffer: {size} bytes"),
        Err(error) => tracing::warn!("UDP receive buffer not enlarged: {error}"),
    }
}

/// Queues of the tasks that own the sessions.
pub(super) struct Targets {
    /// Voice task.
    pub(super) voice: mpsc::Sender<Datagram>,
    /// Screen tasks.
    pub(super) screen: ScreenInboxes,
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
                        MediaSession::Screen => targets.screen.of(key.user),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_receive_buffer_is_never_reduced() {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let size = |socket: &UdpSocket| SockRef::from(socket).recv_buffer_size().unwrap();
        let before = size(&socket);
        enlarge_buffer(&socket);
        let after = size(&socket);
        assert!(after >= before, "{after} < {before}");
        enlarge_buffer(&socket);
        assert_eq!(size(&socket), after);
    }
}
