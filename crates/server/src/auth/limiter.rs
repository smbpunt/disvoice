//! Limite des tentatives de connexion échouées par adresse IP.
//!
//! Fenêtre glissante : une adresse qui cumule `max_failures` échecs sur la
//! durée de la fenêtre est refusée jusqu'à ce que le plus ancien sorte de la
//! fenêtre. Type pur : l'heure est passée en paramètre.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;

use disvoice_protocol::Timestamp;

/// Nombre d'adresses suivies au-delà duquel les entrées périmées sont purgées.
const PRUNE_THRESHOLD: usize = 4096;

/// Réglages de la limite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LimiterPolicy {
    /// Échecs tolérés dans la fenêtre.
    pub(crate) max_failures: usize,
    /// Durée de la fenêtre, en millisecondes.
    pub(crate) window_millis: i64,
}

impl LimiterPolicy {
    /// Réglage du serveur : 5 échecs par minute.
    pub(crate) const DEFAULT: LimiterPolicy = LimiterPolicy {
        max_failures: 5,
        window_millis: 60_000,
    };
}

/// Adresse bloquée : délai avant de pouvoir réessayer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Blocked {
    /// Secondes restantes (arrondi supérieur, au moins 1).
    pub(crate) retry_after_secs: u64,
}

/// Compteur d'échecs par adresse IP.
#[derive(Debug)]
pub(crate) struct AttemptLimiter {
    policy: LimiterPolicy,
    failures: HashMap<IpAddr, VecDeque<Timestamp>>,
}

impl AttemptLimiter {
    /// Limiteur vide.
    pub(crate) fn new(policy: LimiterPolicy) -> Self {
        Self {
            policy,
            failures: HashMap::new(),
        }
    }

    /// Cette adresse peut-elle tenter une connexion à `now` ?
    pub(crate) fn check(&mut self, ip: IpAddr, now: Timestamp) -> Result<(), Blocked> {
        let policy = self.policy;
        let Some(times) = self.failures.get_mut(&ip) else {
            return Ok(());
        };
        drop_expired(times, now, policy.window_millis);
        if times.is_empty() {
            self.failures.remove(&ip);
            return Ok(());
        }
        if times.len() < policy.max_failures {
            return Ok(());
        }
        let oldest = times.front().copied().unwrap_or(now);
        let remaining_millis = (oldest.0 + policy.window_millis - now.0).max(1);
        let retry_after_secs = u64::try_from((remaining_millis + 999) / 1000).unwrap_or(1);
        Err(Blocked { retry_after_secs })
    }

    /// Ouvre une tentative : refusée si l'adresse est bloquée, sinon comptée
    /// d'avance comme un échec. Ainsi, des tentatives lancées en parallèle ne
    /// dépassent jamais la limite. Une tentative réussie est ensuite
    /// pardonnée avec `forgive`.
    pub(crate) fn begin(&mut self, ip: IpAddr, now: Timestamp) -> Result<(), Blocked> {
        self.check(ip, now)?;
        self.record_failure(ip, now);
        Ok(())
    }

    /// Annule la dernière tentative comptée pour cette adresse (réussite, ou
    /// refus qui n'est pas une tentative d'intrusion).
    pub(crate) fn forgive(&mut self, ip: IpAddr) {
        if let Some(times) = self.failures.get_mut(&ip) {
            times.pop_back();
            if times.is_empty() {
                self.failures.remove(&ip);
            }
        }
    }

    /// Enregistre un échec de connexion de cette adresse.
    pub(crate) fn record_failure(&mut self, ip: IpAddr, now: Timestamp) {
        if self.failures.len() >= PRUNE_THRESHOLD {
            self.prune(now);
        }
        let times = self.failures.entry(ip).or_default();
        drop_expired(times, now, self.policy.window_millis);
        times.push_back(now);
        // Inutile de garder plus d'échecs que le seuil.
        while times.len() > self.policy.max_failures {
            times.pop_front();
        }
    }

    fn prune(&mut self, now: Timestamp) {
        let window = self.policy.window_millis;
        self.failures.retain(|_, times| {
            drop_expired(times, now, window);
            !times.is_empty()
        });
    }
}

fn drop_expired(times: &mut VecDeque<Timestamp>, now: Timestamp, window_millis: i64) {
    while times
        .front()
        .is_some_and(|time| now.0 - time.0 >= window_millis)
    {
        times.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: LimiterPolicy = LimiterPolicy {
        max_failures: 3,
        window_millis: 10_000,
    };

    fn ip(last: u8) -> IpAddr {
        IpAddr::from([192, 0, 2, last])
    }

    #[test]
    fn blocks_after_max_failures_then_recovers() {
        let mut limiter = AttemptLimiter::new(POLICY);
        for second in 0..3 {
            assert!(limiter.check(ip(1), Timestamp(second * 1000)).is_ok());
            limiter.record_failure(ip(1), Timestamp(second * 1000));
        }
        let blocked = limiter.check(ip(1), Timestamp(3_000)).unwrap_err();
        assert_eq!(blocked.retry_after_secs, 7);
        // Une autre adresse n'est pas touchée.
        assert!(limiter.check(ip(2), Timestamp(3_000)).is_ok());
        // Le premier échec sort de la fenêtre à 10 s.
        assert!(limiter.check(ip(1), Timestamp(9_999)).is_err());
        assert!(limiter.check(ip(1), Timestamp(10_000)).is_ok());
    }

    #[test]
    fn old_failures_do_not_count() {
        let mut limiter = AttemptLimiter::new(POLICY);
        limiter.record_failure(ip(1), Timestamp(0));
        limiter.record_failure(ip(1), Timestamp(1_000));
        limiter.record_failure(ip(1), Timestamp(20_000));
        assert!(limiter.check(ip(1), Timestamp(20_001)).is_ok());
    }

    #[test]
    fn parallel_attempts_cannot_exceed_the_limit() {
        let mut limiter = AttemptLimiter::new(POLICY);
        for _ in 0..3 {
            assert!(limiter.begin(ip(1), Timestamp(0)).is_ok());
        }
        assert!(limiter.begin(ip(1), Timestamp(0)).is_err());
        limiter.forgive(ip(1));
        assert!(limiter.begin(ip(1), Timestamp(0)).is_ok());
    }

    #[test]
    fn forgiven_attempts_do_not_count() {
        let mut limiter = AttemptLimiter::new(POLICY);
        for _ in 0..10 {
            limiter.begin(ip(1), Timestamp(0)).unwrap();
            limiter.forgive(ip(1));
        }
        assert!(limiter.failures.is_empty());
    }

    #[test]
    fn prune_forgets_expired_addresses() {
        let mut limiter = AttemptLimiter::new(POLICY);
        limiter.record_failure(ip(1), Timestamp(0));
        limiter.prune(Timestamp(60_000));
        assert!(limiter.failures.is_empty());
    }
}
