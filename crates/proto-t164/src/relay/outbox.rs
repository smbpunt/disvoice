//! Datagrams of a task that the socket refused, kept in order until it has
//! room again. Each task has its own: the voice never waits behind the
//! pictures, only behind what is already in the socket.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::SocketAddr;

use tokio::net::UdpSocket;

use super::meter::Meter;

/// Beyond this, the oldest are dropped: about 250 ms of a 1 Gbit/s link.
const LIMIT_BYTES: usize = 32_000_000;

/// Refused datagrams of a task.
#[derive(Debug, Default)]
pub(super) struct Outbox {
    enabled: bool,
    waiting: VecDeque<(SocketAddr, Vec<u8>)>,
    bytes: usize,
}

impl Outbox {
    pub(super) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            ..Self::default()
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// Sends now, or keeps for later behind those already waiting.
    pub(super) fn send(
        &mut self,
        socket: &UdpSocket,
        meter: &mut Meter,
        destination: SocketAddr,
        data: impl Into<Vec<u8>> + AsRef<[u8]>,
    ) {
        if self.waiting.is_empty() && !attempt(socket, meter, destination, data.as_ref()) {
            return;
        }
        if !self.enabled {
            meter.stats.refused += 1;
            return;
        }
        meter.stats.deferred += 1;
        let data = data.into();
        self.bytes += data.len();
        self.waiting.push_back((destination, data));
        while self.bytes > LIMIT_BYTES {
            if let Some((_, data)) = self.waiting.pop_front() {
                self.bytes -= data.len();
                meter.stats.refused += 1;
            }
        }
    }

    /// The socket has room again.
    pub(super) fn drain(&mut self, socket: &UdpSocket, meter: &mut Meter) {
        while let Some((destination, data)) = self.waiting.front() {
            if attempt(socket, meter, *destination, data) {
                return;
            }
            self.bytes -= data.len();
            self.waiting.pop_front();
        }
    }
}

/// Sends a datagram; `true` if the socket has no room for it.
fn attempt(socket: &UdpSocket, meter: &mut Meter, destination: SocketAddr, data: &[u8]) -> bool {
    match socket.try_send_to(data, destination) {
        Ok(length) => {
            meter.stats.sent += 1;
            meter.stats.sent_bytes += length as u64;
            false
        }
        Err(error) if error.kind() == ErrorKind::WouldBlock => true,
        Err(_) => {
            meter.stats.failed += 1;
            false
        }
    }
}
