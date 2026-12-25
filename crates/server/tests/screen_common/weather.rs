//! Network of a test client: its socket, and the pictures it loses on purpose.

use std::net::IpAddr;
use std::time::Instant;

use socket2::SockRef;
use tokio::net::UdpSocket;
use tokio::sync::watch;

use super::{H264_PAYLOAD_TYPE, H264_RTX_PAYLOAD_TYPE, Network};

/// Room asked of the system for the datagrams not read yet: a loaded machine
/// leaves the client without a turn for a while, and what overflows is lost.
const SOCKET_BUFFER: usize = 4 * 1024 * 1024;

/// Socket of a client on this interface.
pub(super) async fn open_socket(local_ip: IpAddr) -> UdpSocket {
    let socket = UdpSocket::bind((local_ip, 0)).await.unwrap();
    // The system grants less if its limit is lower.
    let _ = SockRef::from(&socket).set_recv_buffer_size(SOCKET_BUFFER);
    socket
}

/// State of the network of a client.
pub(super) struct Weather {
    network: watch::Receiver<Network>,
    /// First picture packet since the network is what it is.
    first: Option<Instant>,
    packets: u32,
}

impl Weather {
    pub(super) fn new(network: watch::Receiver<Network>) -> Self {
        Self {
            network,
            first: None,
            packets: 0,
        }
    }

    /// What the network is now.
    pub(super) fn network(&self) -> Network {
        *self.network.borrow()
    }

    /// Is this datagram lost? Only those of the pictures are, whose payload
    /// type stays readable in the encrypted packet.
    pub(super) fn loses(&mut self, datagram: &[u8]) -> bool {
        if self.network.has_changed().unwrap_or(false) {
            self.network.mark_unchanged();
            self.first = None;
            self.packets = 0;
        }
        let [128..=191, kind, ..] = datagram else {
            return false;
        };
        let network = *self.network.borrow();
        let kind = kind & 0x7F;
        if kind == H264_RTX_PAYLOAD_TYPE {
            return matches!(network, Network::Lossy(_) | Network::LosesStart(_));
        }
        if kind != H264_PAYLOAD_TYPE {
            return false;
        }
        self.packets += 1;
        let first = *self.first.get_or_insert_with(Instant::now);
        match network {
            Network::Sound | Network::Narrow(_) => false,
            Network::Lossy(every) => self.packets.is_multiple_of(every),
            Network::LosesStart(duration) => first.elapsed() < duration,
        }
    }
}
