//! Losses of the pictures on their way to a test client.

use std::time::Instant;

use tokio::sync::watch;

use super::{H264_PAYLOAD_TYPE, H264_RTX_PAYLOAD_TYPE, Network};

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

    /// Is this datagram lost? Only those of the pictures are, whose payload
    /// type stays readable in the encrypted packet.
    pub(super) fn loses(&mut self, datagram: &[u8]) -> bool {
        if self.network.has_changed().unwrap_or(false) {
            self.network.mark_unchanged();
            self.first = None;
        }
        let [128..=191, kind, ..] = datagram else {
            return false;
        };
        let network = *self.network.borrow();
        let kind = kind & 0x7F;
        if network == Network::Sound {
            return false;
        }
        if kind == H264_RTX_PAYLOAD_TYPE {
            return true;
        }
        if kind != H264_PAYLOAD_TYPE {
            return false;
        }
        self.packets += 1;
        let first = *self.first.get_or_insert_with(Instant::now);
        match network {
            Network::Sound => false,
            Network::Lossy(every) => self.packets.is_multiple_of(every),
            Network::LosesStart(duration) => first.elapsed() < duration,
        }
    }
}
