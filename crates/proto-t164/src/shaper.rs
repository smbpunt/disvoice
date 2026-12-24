//! Simulated link, pure logic: rate, queue, delay, jitter, random loss. The
//! caller gives the datagrams and takes back those that are due.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Properties of one direction of a link.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LinkProfile {
    /// Rate, in kbit/s; 0: unlimited.
    pub kbps: u32,
    /// Queue of the bottleneck, in milliseconds; beyond it, datagrams drop.
    pub queue_ms: u32,
    /// Fixed delay, in milliseconds.
    pub delay_ms: u32,
    /// Random extra delay, uniform between 0 and this, in milliseconds.
    pub jitter_ms: u32,
    /// Do datagrams overtake each other because of the jitter?
    pub reorder: bool,
    /// Random loss, per thousand.
    pub loss_permille: u32,
}

impl LinkProfile {
    /// Does the link leave the datagrams alone?
    pub fn is_transparent(&self) -> bool {
        *self == Self::default()
    }

    /// Bottleneck of `kbps` with the usual home router queue (200 ms) and a
    /// 20 ms one-way delay.
    pub fn bottleneck(kbps: u32) -> Self {
        Self {
            kbps,
            queue_ms: 200,
            delay_ms: 10,
            ..Self::default()
        }
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Held {
    due: Instant,
    order: u64,
    peer: SocketAddr,
    data: Vec<u8>,
}

/// One direction of a simulated link.
#[derive(Debug)]
pub struct Shaper {
    profile: LinkProfile,
    held: BinaryHeap<Reverse<Held>>,
    /// End of the transmission of the last accepted datagram.
    free_at: Option<Instant>,
    last_due: Option<Instant>,
    order: u64,
    random: u64,
    /// Datagrams dropped by the queue or by the random loss.
    pub dropped: u64,
}

impl Shaper {
    /// Transparent link; `seed` drives jitter and loss.
    pub fn new(seed: u64) -> Self {
        Self {
            profile: LinkProfile::default(),
            held: BinaryHeap::new(),
            free_at: None,
            last_due: None,
            order: 0,
            random: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            dropped: 0,
        }
    }

    /// Changes the link; what is already queued keeps its deadline.
    pub fn set(&mut self, profile: LinkProfile) {
        self.profile = profile;
        self.free_at = None;
    }

    /// Nothing to simulate and nothing left inside?
    pub fn is_idle(&self) -> bool {
        self.profile.is_transparent() && self.held.is_empty()
    }

    fn random(&mut self) -> u64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        self.random
    }

    /// A datagram enters the link at `now`.
    pub fn push(&mut self, now: Instant, peer: SocketAddr, data: Vec<u8>) {
        let profile = self.profile;
        if profile.loss_permille > 0 && self.random() % 1000 < u64::from(profile.loss_permille) {
            self.dropped += 1;
            return;
        }
        let mut due = now;
        if profile.kbps > 0 {
            let start = self.free_at.map_or(now, |free| free.max(now));
            if start - now > Duration::from_millis(u64::from(profile.queue_ms)) {
                self.dropped += 1;
                return;
            }
            // 28 bytes of IPv4 and UDP headers, counted by a real link.
            let bits = (data.len() as u64 + 28) * 8;
            due = start + Duration::from_micros(bits * 1000 / u64::from(profile.kbps));
            self.free_at = Some(due);
        }
        due += Duration::from_millis(u64::from(profile.delay_ms));
        if profile.jitter_ms > 0 {
            due += Duration::from_micros(self.random() % (u64::from(profile.jitter_ms) * 1000));
        }
        if !profile.reorder {
            due = self.last_due.map_or(due, |last| due.max(last));
        }
        self.last_due = Some(due);
        self.order += 1;
        self.held.push(Reverse(Held {
            due,
            order: self.order,
            peer,
            data,
        }));
    }

    /// Next datagram that leaves the link at `now`.
    pub fn pop(&mut self, now: Instant) -> Option<(SocketAddr, Vec<u8>)> {
        if self.held.peek()?.0.due > now {
            return None;
        }
        self.held.pop().map(|Reverse(held)| (held.peer, held.data))
    }

    /// When the next datagram leaves.
    pub fn deadline(&self) -> Option<Instant> {
        self.held.peek().map(|held| held.0.due)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_queue_and_order_hold() {
        let now = Instant::now();
        let peer = SocketAddr::from(([127, 0, 0, 1], 1));
        let mut link = Shaper::new(1);
        link.set(LinkProfile {
            kbps: 1000,
            queue_ms: 100,
            jitter_ms: 30,
            ..LinkProfile::default()
        });
        // 1 000 bytes with headers: 8 ms each; 100 ms of queue.
        for index in 0..40u8 {
            link.push(now, peer, vec![index; 972]);
        }
        assert_eq!(link.dropped, 40 - 13);
        let end = now + Duration::from_secs(1);
        let order: Vec<u8> =
            std::iter::from_fn(|| link.pop(end).map(|(_, data)| data[0])).collect();
        assert_eq!(order, (0..13).collect::<Vec<u8>>());
    }
}
