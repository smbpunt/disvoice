//! Link towards a test client: rate, queue and delay, in order. The session
//! gives it the datagrams as they arrive, and takes them back when they would
//! have arrived.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use super::Network;

/// Queue of the bottleneck: beyond it, the datagrams are lost.
const QUEUE: Duration = Duration::from_millis(200);

/// Way of a datagram on a narrow link, apart from the queue.
const DELAY: Duration = Duration::from_millis(20);

/// Headers of a datagram on the way (IPv4 and UDP), in bytes.
const HEADERS: usize = 28;

/// One direction of a link.
#[derive(Debug, Default)]
pub(super) struct Narrow {
    held: VecDeque<(Instant, SocketAddr, Vec<u8>)>,
    /// End of the transmission of the last datagram accepted.
    free_at: Option<Instant>,
    /// Datagrams that did not fit in the queue.
    pub(super) lost: u64,
}

impl Narrow {
    /// A datagram enters the link, as `network` is at `now`.
    pub(super) fn push(
        &mut self,
        network: Network,
        now: Instant,
        source: SocketAddr,
        datagram: &[u8],
    ) {
        let start = self.free_at.map_or(now, |free| free.max(now));
        let (delay, sending) = match network {
            Network::Narrow(kbps) => {
                if start - now > QUEUE {
                    self.lost += 1;
                    return;
                }
                let bits = (datagram.len() + HEADERS) as u64 * 8;
                (DELAY, Duration::from_micros(bits * 1_000 / u64::from(kbps)))
            }
            Network::DropsOnce { delay, .. } => (delay, Duration::ZERO),
            Network::Sound | Network::Lossy(_) | Network::LosesStart(_) => {
                (Duration::ZERO, Duration::ZERO)
            }
        };
        self.free_at = Some(start + sending);
        // Never before those of a slower link that are still on their way.
        let last = self.held.back().map_or(now, |(due, ..)| *due);
        let due = (start + sending + delay).max(last);
        self.held.push_back((due, source, datagram.to_vec()));
    }

    /// Next datagram arrived at `now`.
    pub(super) fn pop(&mut self, now: Instant) -> Option<(SocketAddr, Vec<u8>)> {
        self.held
            .pop_front_if(|(due, ..)| *due <= now)
            .map(|(_, source, datagram)| (source, datagram))
    }

    /// Arrival of the next one.
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.held.front().map(|(due, ..)| *due)
    }
}
