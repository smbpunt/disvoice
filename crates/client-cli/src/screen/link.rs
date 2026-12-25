//! Slow link towards a simulated viewer (F487): rate, queue and delay, in
//! order. The session gives it the datagrams as they arrive and takes them
//! back when they would have arrived. Pure logic.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

/// Queue of the bottleneck: beyond it, the datagrams are lost.
const QUEUE: Duration = Duration::from_millis(200);

/// Way of a datagram, apart from the queue.
const DELAY: Duration = Duration::from_millis(20);

/// Headers of a datagram on the way (IPv4 and UDP), in bytes.
pub(super) const HEADERS: usize = 28;

/// One direction of a slow link.
#[derive(Debug)]
pub(super) struct SlowLink {
    kbps: u32,
    held: VecDeque<(Instant, SocketAddr, Vec<u8>)>,
    /// End of the transmission of the last datagram accepted.
    free_at: Option<Instant>,
}

impl SlowLink {
    /// Link of this rate, empty.
    pub(super) fn new(kbps: u32) -> Self {
        Self {
            kbps: kbps.max(1),
            held: VecDeque::new(),
            free_at: None,
        }
    }

    /// A datagram enters the link at `now`; lost if the queue is full.
    pub(super) fn push(&mut self, now: Instant, source: SocketAddr, datagram: &[u8]) {
        let start = self.free_at.map_or(now, |free| free.max(now));
        if start - now > QUEUE {
            return;
        }
        let bits = (datagram.len() + HEADERS) as u64 * 8;
        let sent = start + Duration::from_micros(bits * 1_000 / u64::from(self.kbps));
        self.free_at = Some(sent);
        self.held
            .push_back((sent + DELAY, source, datagram.to_vec()));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_link_delays_then_loses_what_does_not_fit() {
        let source = SocketAddr::from(([127, 0, 0, 1], 9));
        let start = Instant::now();
        // 1,000 bits a millisecond: 10 ms for each datagram.
        let mut link = SlowLink::new(1_000);
        let datagram = vec![0; 1_250 - HEADERS];
        for _ in 0..40 {
            link.push(start, source, &datagram);
        }
        let first = start + Duration::from_millis(30);
        assert_eq!(link.deadline(), Some(first));
        assert!(link.pop(first - Duration::from_millis(1)).is_none());
        let end = start + Duration::from_secs(1);
        let arrived = std::iter::from_fn(|| link.pop(end)).count();
        assert_eq!(arrived, 21, "200 ms of queue, and the one being sent");
        // Empty again: nothing is left of the queue.
        link.push(end, source, &datagram);
        assert_eq!(link.deadline(), Some(end + Duration::from_millis(30)));
    }
}
