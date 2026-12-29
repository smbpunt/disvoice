//! Load test counts and verdict: pure logic, no network.

use std::collections::{BTreeSet, HashMap};

use disvoice_protocol::UserId;

use crate::synthetic;

/// Marker of warm-up frames (not measured), in the frame sequence number.
pub(super) const WARMUP_FLAG: u64 = 1 << 63;

/// What a listener receives from its speakers during the measurement.
#[derive(Debug, Default)]
pub(super) struct ListenerStats {
    frames_per_speaker: u64,
    expected: BTreeSet<u64>,
    /// For each speaker, the measured frame numbers received.
    seen: HashMap<u64, Vec<bool>>,
    warmed: BTreeSet<u64>,
    misattributed: u64,
    duplicates: u64,
    delays_us: Vec<u64>,
}

/// Result of a listener.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Counts {
    /// Frames the channel's speakers sent during the measurement.
    pub(super) expected: u64,
    /// Distinct frames received.
    pub(super) received: u64,
    /// Frames that never arrived.
    pub(super) lost: u64,
    /// Frames from a sender other than the announced speaker, or from a
    /// speaker of another channel.
    pub(super) misattributed: u64,
    /// Frames received twice.
    pub(super) duplicates: u64,
}

impl std::ops::AddAssign for Counts {
    fn add_assign(&mut self, other: Self) {
        self.expected += other.expected;
        self.received += other.received;
        self.lost += other.lost;
        self.misattributed += other.misattributed;
        self.duplicates += other.duplicates;
    }
}

impl ListenerStats {
    /// Listener expecting `frames_per_speaker` measured frames per speaker.
    pub(super) fn new(frames_per_speaker: u64) -> Self {
        Self {
            frames_per_speaker,
            ..Self::default()
        }
    }

    /// Speakers of the channel (self excluded), known once everyone has joined.
    pub(super) fn expect(&mut self, speakers: impl IntoIterator<Item = UserId>) {
        self.expected = speakers.into_iter().map(UserId::get).collect();
    }

    /// Has at least one warm-up frame been received from each speaker?
    pub(super) fn is_warm(&self) -> bool {
        self.expected.is_subset(&self.warmed)
    }

    /// Records a frame received on the track of `speaker` at `now_us`.
    pub(super) fn record(&mut self, speaker: UserId, payload: &[u8], now_us: u64) {
        let Some(header) = synthetic::decode(payload) else {
            self.misattributed += 1;
            return;
        };
        if header.sender != speaker.get() || !self.expected.contains(&header.sender) {
            self.misattributed += 1;
            return;
        }
        if header.sequence & WARMUP_FLAG != 0 {
            self.warmed.insert(header.sender);
            return;
        }
        let total = usize::try_from(self.frames_per_speaker).unwrap_or(usize::MAX);
        let Ok(index) = usize::try_from(header.sequence) else {
            self.misattributed += 1;
            return;
        };
        if index >= total {
            self.misattributed += 1;
            return;
        }
        let seen = self
            .seen
            .entry(header.sender)
            .or_insert_with(|| vec![false; total]);
        if seen[index] {
            self.duplicates += 1;
            return;
        }
        seen[index] = true;
        self.delays_us
            .push(now_us.saturating_sub(header.sent_at_us));
    }

    /// Result of the measurement.
    pub(super) fn counts(&self) -> Counts {
        let expected = self.frames_per_speaker * self.expected.len() as u64;
        let received = self.delays_us.len() as u64;
        Counts {
            expected,
            received,
            lost: expected.saturating_sub(received),
            misattributed: self.misattributed,
            duplicates: self.duplicates,
        }
    }

    /// Delivery delays of the received frames, in microseconds.
    pub(super) fn into_delays(self) -> Vec<u64> {
        self.delays_us
    }
}

/// Relay delay, from sending to reception, in microseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Delays {
    pub(super) median_us: u64,
    pub(super) p95_us: u64,
    pub(super) max_us: u64,
}

impl Delays {
    /// Median, 95th percentile and maximum; `None` without any frame.
    pub(super) fn of(mut delays: Vec<u64>) -> Option<Self> {
        delays.sort_unstable();
        let max_us = *delays.last()?;
        Some(Self {
            median_us: percentile(&delays, 50),
            p95_us: percentile(&delays, 95),
            max_us,
        })
    }
}

/// Percentile `p` (nearest rank) of a sorted non-empty list.
pub(super) fn percentile(sorted: &[u64], p: usize) -> u64 {
    let rank = (sorted.len() * p).div_ceil(100).max(1);
    sorted[rank.min(sorted.len()) - 1]
}

/// Server memory sampled during the test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MemoryReading {
    /// No source given: the threshold does not apply.
    NotRequested,
    /// Source given but unreadable: the threshold cannot be checked.
    Unreadable,
    /// RSS peak, in KiB.
    Peak(u64),
}

/// Microseconds to milliseconds.
pub(super) fn ms(us: u64) -> f64 {
    us as f64 / 1000.0
}

/// KiB to MiB.
pub(super) fn mib(kib: u64) -> f64 {
    kib as f64 / 1024.0
}

/// Failure thresholds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Limits {
    pub(super) max_loss_percent: f64,
    pub(super) max_p95_delay_ms: f64,
    pub(super) max_rss_mib: f64,
}

/// Crossed threshold.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Failure {
    /// No measured frame received.
    NoFrames,
    /// Too many losses (percentage).
    Loss(f64),
    /// Misattributed frames (there must be none).
    Misattributed(u64),
    /// 95th percentile delay too long (ms).
    Delay(f64),
    /// Server memory too high (MiB).
    Memory(f64),
    /// Memory requested but impossible to read.
    MemoryUnreadable,
}

/// Thresholds crossed by the measurement; empty if it succeeds.
pub(super) fn verdict(
    totals: Counts,
    delays: Option<Delays>,
    memory: MemoryReading,
    limits: Limits,
) -> Vec<Failure> {
    let mut failures = Vec::new();
    if totals.received == 0 || delays.is_none() {
        failures.push(Failure::NoFrames);
    }
    let loss = loss_percent(totals);
    if loss > limits.max_loss_percent {
        failures.push(Failure::Loss(loss));
    }
    if totals.misattributed > 0 {
        failures.push(Failure::Misattributed(totals.misattributed));
    }
    if let Some(delays) = delays {
        let p95_ms = ms(delays.p95_us);
        if p95_ms > limits.max_p95_delay_ms {
            failures.push(Failure::Delay(p95_ms));
        }
    }
    match memory {
        MemoryReading::NotRequested => {}
        MemoryReading::Unreadable => failures.push(Failure::MemoryUnreadable),
        MemoryReading::Peak(kib) if mib(kib) > limits.max_rss_mib => {
            failures.push(Failure::Memory(mib(kib)));
        }
        MemoryReading::Peak(_) => {}
    }
    failures
}

/// Percentage of lost frames.
pub(super) fn loss_percent(counts: Counts) -> f64 {
    if counts.expected == 0 {
        return 0.0;
    }
    counts.lost as f64 * 100.0 / counts.expected as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::{Header, encode};

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn frame(sender: u64, sequence: u64, sent_at_us: u64) -> Vec<u8> {
        encode(
            Header {
                sender,
                sequence,
                sent_at_us,
            },
            64,
        )
    }

    #[test]
    fn counts_losses_duplicates_and_misattribution() {
        let mut stats = ListenerStats::new(4);
        stats.expect([user(1), user(2)]);
        assert!(!stats.is_warm());
        stats.record(user(1), &frame(1, WARMUP_FLAG | 7, 0), 0);
        stats.record(user(2), &frame(2, WARMUP_FLAG, 0), 0);
        assert!(stats.is_warm());
        for sequence in 0..4 {
            stats.record(user(1), &frame(1, sequence, 1_000), 3_000);
        }
        stats.record(user(1), &frame(1, 0, 1_000), 3_000);
        stats.record(user(2), &frame(2, 1, 1_000), 2_000);
        // Wrong track, speaker of another channel, number outside the measurement.
        stats.record(user(2), &frame(1, 2, 0), 0);
        stats.record(user(9), &frame(9, 0, 0), 0);
        stats.record(user(2), &frame(2, 4, 0), 0);
        let counts = stats.counts();
        assert_eq!(
            counts,
            Counts {
                expected: 8,
                received: 5,
                lost: 3,
                misattributed: 3,
                duplicates: 1,
            }
        );
        assert_eq!(stats.into_delays(), [2_000, 2_000, 2_000, 2_000, 1_000]);
    }

    #[test]
    fn percentiles_use_the_nearest_rank() {
        let delays = Delays::of((1..=100).collect()).unwrap();
        assert_eq!(delays.median_us, 50);
        assert_eq!(delays.p95_us, 95);
        assert_eq!(delays.max_us, 100);
        assert_eq!(Delays::of(vec![7]).unwrap().p95_us, 7);
        assert_eq!(Delays::of(Vec::new()), None);
    }

    #[test]
    fn verdict_checks_every_limit() {
        let limits = Limits {
            max_loss_percent: 1.0,
            max_p95_delay_ms: 40.0,
            max_rss_mib: 256.0,
        };
        let good = Counts {
            expected: 1000,
            received: 995,
            lost: 5,
            ..Counts::default()
        };
        let fast = Delays {
            median_us: 1_000,
            p95_us: 2_000,
            max_us: 9_000,
        };
        assert!(verdict(good, Some(fast), MemoryReading::Peak(100 * 1024), limits).is_empty());
        let bad = Counts {
            lost: 20,
            received: 980,
            misattributed: 1,
            ..good
        };
        let slow = Delays {
            p95_us: 50_000,
            ..fast
        };
        let failures = verdict(bad, Some(slow), MemoryReading::Peak(300 * 1024), limits);
        assert_eq!(
            failures,
            [
                Failure::Loss(2.0),
                Failure::Misattributed(1),
                Failure::Delay(50.0),
                Failure::Memory(300.0)
            ]
        );
        assert_eq!(
            verdict(Counts::default(), None, MemoryReading::Unreadable, limits),
            [Failure::NoFrames, Failure::MemoryUnreadable]
        );
    }
}
