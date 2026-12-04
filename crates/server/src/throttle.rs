//! Anti-inondation : une rafale de trames, puis un débit soutenu.
//!
//! - WebSocket : au-delà, les trames d'une session sont traitées en retard
//!   (sans erreur) ; un client normal ne le voit jamais, un client qui
//!   inonde le serveur est ralenti, et la pression remonte jusqu'à lui par
//!   TCP ([`Throttle::admit`]).
//! - Audio : au-delà, les trames d'un participant sont jetées au lieu d'être
//!   relayées à tout le canal ([`Throttle::try_admit`]).
//! - Partage d'écran : la même règle compte des octets au lieu de trames
//!   ([`Throttle::try_admit_many`], voir `voice::screen::budget`).
//!
//! Logique pure (algorithme GCRA, « seau percé ») : l'instant est passé en
//! paramètre, pour tester sans attendre.

use std::time::{Duration, Instant};

/// Rafale et débit autorisés à une session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ThrottlePolicy {
    /// Trames acceptées d'affilée sans attente.
    pub(crate) burst: u32,
    /// Trames par seconde une fois la rafale épuisée.
    pub(crate) per_second: u32,
}

impl ThrottlePolicy {
    /// Trames WebSocket d'une session : large pour un humain (chat, vocal,
    /// administration), étroit pour un robot.
    pub(crate) const SIGNALING: Self = Self {
        burst: 40,
        per_second: 10,
    };

    /// Trames audio relayées d'un participant : 50 par seconde en temps
    /// normal (une toutes les 20 ms), avec de la marge pour la gigue.
    /// Au-delà, un client ferait relayer un flot sans limite à tout le canal.
    pub(crate) const MEDIA: Self = Self {
        burst: 50,
        per_second: 60,
    };
}

/// Cadence d'une session.
#[derive(Debug)]
pub(crate) struct Throttle {
    /// Écart entre deux trames au débit soutenu.
    interval: Duration,
    /// Avance tolérée sur ce débit : la rafale.
    tolerance: Duration,
    /// Instant théorique de la prochaine trame au débit soutenu.
    next: Instant,
}

impl Throttle {
    /// Cadence neuve : la rafale entière est disponible à `now`.
    pub(crate) fn new(policy: ThrottlePolicy, now: Instant) -> Self {
        let interval = Duration::from_secs(1) / policy.per_second.max(1);
        Self {
            interval,
            tolerance: interval * policy.burst.max(1).saturating_sub(1),
            next: now,
        }
    }

    /// Compte une trame reçue à `now` ; rend le délai à attendre avant de
    /// la traiter (nul tant que la session reste dans sa rafale).
    pub(crate) fn admit(&mut self, now: Instant) -> Duration {
        let theoretical = self.next.max(now);
        let wait = self.wait(theoretical, now);
        self.next = theoretical + self.interval;
        wait
    }

    /// Accepte une trame reçue à `now` si elle tient dans la cadence ; une
    /// trame refusée ne compte pas.
    pub(crate) fn try_admit(&mut self, now: Instant) -> bool {
        self.try_admit_many(now, 1)
    }

    /// Accepte `count` unités d'un coup (les octets d'une image) si elles
    /// tiennent entières dans la rafale, dette en cours comprise ;
    /// refusées, elles ne comptent pas. Un paquet plus grand que la rafale
    /// ne passe donc jamais.
    pub(crate) fn try_admit_many(&mut self, now: Instant, count: u32) -> bool {
        let theoretical = self.next.max(now);
        let last_unit = theoretical + self.interval * count.saturating_sub(1);
        let accepted = count > 0 && self.wait(last_unit, now).is_zero();
        if accepted {
            self.next = theoretical + self.interval * count;
        }
        accepted
    }

    /// Compte `count` unités reçues à `now` sans jamais les refuser (ce qui
    /// est déjà borné ailleurs) : elles creusent la dette des suivantes.
    pub(crate) fn charge(&mut self, now: Instant, count: u32) {
        self.next = self.next.max(now) + self.interval * count;
    }

    /// Attente imposée à une trame dont l'instant théorique est `theoretical`.
    fn wait(&self, theoretical: Instant, now: Instant) -> Duration {
        theoretical
            .checked_sub(self.tolerance)
            .map_or(Duration::ZERO, |earliest| {
                earliest.saturating_duration_since(now)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: ThrottlePolicy = ThrottlePolicy {
        burst: 4,
        per_second: 10,
    };

    #[test]
    fn burst_passes_then_the_rate_applies() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        for _ in 0..4 {
            assert_eq!(throttle.admit(start), Duration::ZERO);
        }
        assert_eq!(throttle.admit(start), Duration::from_millis(100));
        assert_eq!(throttle.admit(start), Duration::from_millis(200));
    }

    #[test]
    fn a_steady_pace_under_the_rate_never_waits() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        for step in 0..100 {
            let now = start + Duration::from_millis(100) * step;
            assert_eq!(throttle.admit(now), Duration::ZERO);
        }
    }

    #[test]
    fn refused_frames_do_not_count() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        let accepted = (0..100).filter(|_| throttle.try_admit(start)).count();
        assert_eq!(accepted, 4);
        // Un flot continu n'use pas la cadence : la trame suivante, à son
        // heure, passe.
        assert!(throttle.try_admit(start + Duration::from_millis(100)));
        assert!(!throttle.try_admit(start + Duration::from_millis(100)));
    }

    #[test]
    fn many_units_count_as_much_as_single_ones() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        assert!(throttle.try_admit_many(start, 4));
        // Rafale épuisée d'un coup : la suite attend le débit soutenu.
        assert!(!throttle.try_admit(start));
        assert!(throttle.try_admit(start + Duration::from_millis(100)));
        // Dette et paquet ensemble ne dépassent jamais la rafale.
        let later = start + Duration::from_secs(10);
        assert!(throttle.try_admit_many(later, 3));
        assert!(!throttle.try_admit_many(later, 2));
        assert!(throttle.try_admit_many(later, 1));
        assert!(throttle.try_admit_many(later + Duration::from_millis(200), 2));
    }

    #[test]
    fn a_packet_larger_than_the_burst_never_passes() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        assert!(!throttle.try_admit_many(start, 5));
        assert!(!throttle.try_admit_many(start + Duration::from_secs(60), 5));
        assert!(throttle.try_admit_many(start, 4));
    }

    #[test]
    fn charged_units_are_never_refused_but_delay_the_next_ones() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        throttle.charge(start, 6);
        assert!(!throttle.try_admit(start));
        // Dette de 6 trames, rafale de 4 : la suivante passe à 300 ms.
        assert!(!throttle.try_admit(start + Duration::from_millis(250)));
        assert!(throttle.try_admit(start + Duration::from_millis(300)));
    }

    #[test]
    fn the_burst_comes_back_after_a_pause() {
        let start = Instant::now();
        let mut throttle = Throttle::new(POLICY, start);
        for _ in 0..6 {
            throttle.admit(start);
        }
        let later = start + Duration::from_secs(1);
        for _ in 0..4 {
            assert_eq!(throttle.admit(later), Duration::ZERO);
        }
        assert!(throttle.admit(later) > Duration::ZERO);
    }
}
