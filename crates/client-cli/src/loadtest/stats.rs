//! Comptes du test de charge et verdict : logique pure, sans réseau.

use std::collections::{BTreeSet, HashMap};

use disvoice_protocol::UserId;

use crate::synthetic;

/// Marque des trames d'amorçage (hors mesure), dans le numéro de trame.
pub(super) const WARMUP_FLAG: u64 = 1 << 63;

/// Ce qu'un auditeur reçoit de ses locuteurs pendant la mesure.
#[derive(Debug, Default)]
pub(super) struct ListenerStats {
    frames_per_speaker: u64,
    expected: BTreeSet<u64>,
    /// Pour chaque locuteur, les numéros de trame mesurée reçus.
    seen: HashMap<u64, Vec<bool>>,
    warmed: BTreeSet<u64>,
    misattributed: u64,
    duplicates: u64,
    delays_us: Vec<u64>,
}

/// Bilan d'un auditeur.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Counts {
    /// Trames que les locuteurs du canal ont émises pendant la mesure.
    pub(super) expected: u64,
    /// Trames distinctes reçues.
    pub(super) received: u64,
    /// Trames jamais arrivées.
    pub(super) lost: u64,
    /// Trames d'un autre émetteur que le locuteur annoncé, ou d'un locuteur
    /// d'un autre canal.
    pub(super) misattributed: u64,
    /// Trames reçues deux fois.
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
    /// Auditeur qui attend `frames_per_speaker` trames mesurées par locuteur.
    pub(super) fn new(frames_per_speaker: u64) -> Self {
        Self {
            frames_per_speaker,
            ..Self::default()
        }
    }

    /// Locuteurs du canal (soi exclu), connus une fois tout le monde entré.
    pub(super) fn expect(&mut self, speakers: impl IntoIterator<Item = UserId>) {
        self.expected = speakers.into_iter().map(UserId::get).collect();
    }

    /// A-t-on reçu au moins une trame d'amorçage de chaque locuteur ?
    pub(super) fn is_warm(&self) -> bool {
        self.expected.is_subset(&self.warmed)
    }

    /// Enregistre une trame reçue sur la piste de `speaker` à `now_us`.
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

    /// Bilan de la mesure.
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

    /// Délais d'acheminement des trames reçues, en microsecondes.
    pub(super) fn into_delays(self) -> Vec<u64> {
        self.delays_us
    }
}

/// Délai de relais, de l'émission à la réception, en microsecondes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Delays {
    pub(super) median_us: u64,
    pub(super) p95_us: u64,
    pub(super) max_us: u64,
}

impl Delays {
    /// Médiane, 95e centile et maximum ; `None` sans aucune trame.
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

/// Centile `p` (rang le plus proche) d'une liste triée non vide.
fn percentile(sorted: &[u64], p: usize) -> u64 {
    let rank = (sorted.len() * p).div_ceil(100).max(1);
    sorted[rank.min(sorted.len()) - 1]
}

/// Mémoire du serveur relevée pendant le test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MemoryReading {
    /// Aucune source donnée : le seuil ne s'applique pas.
    NotRequested,
    /// Source donnée mais illisible : le seuil n'est pas vérifiable.
    Unreadable,
    /// Pic de RSS, en Kio.
    Peak(u64),
}

/// Microsecondes en millisecondes.
pub(super) fn ms(us: u64) -> f64 {
    us as f64 / 1000.0
}

/// Kio en Mio.
pub(super) fn mib(kib: u64) -> f64 {
    kib as f64 / 1024.0
}

/// Seuils d'échec.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Limits {
    pub(super) max_loss_percent: f64,
    pub(super) max_p95_delay_ms: f64,
    pub(super) max_rss_mib: f64,
}

/// Seuil franchi.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Failure {
    /// Aucune trame mesurée reçue.
    NoFrames,
    /// Trop de pertes (pourcentage).
    Loss(f64),
    /// Trames mal attribuées (il n'en faut aucune).
    Misattributed(u64),
    /// Délai au 95e centile trop long (ms).
    Delay(f64),
    /// Mémoire du serveur trop élevée (Mio).
    Memory(f64),
    /// Mémoire demandée mais impossible à lire.
    MemoryUnreadable,
}

/// Seuils franchis par la mesure ; vide si elle réussit.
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

/// Pourcentage de trames perdues.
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
        // Mauvaise piste, locuteur d'un autre canal, numéro hors mesure.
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
