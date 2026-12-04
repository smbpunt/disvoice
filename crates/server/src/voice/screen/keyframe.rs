//! Demandes d'image clé faites au partageur : logique pure. Au plus une
//! demande toutes les 500 ms par partage ; une demande faite trop tôt
//! attend la fin de l'intervalle. Une image clé arrivée sert tous les
//! spectateurs prêts et retire la demande en attente ; elle n'est refaite
//! que si l'un d'eux attend encore (`relay`). Une demande que le
//! partageur ne peut pas recevoir (session absente ou pas établie) est
//! abandonnée : aucune échéance ne reste due sans effet.

use std::time::{Duration, Instant};

/// Intervalle minimal entre deux demandes d'image clé d'un même partage.
pub(crate) const KEYFRAME_INTERVAL: Duration = Duration::from_millis(500);

/// Demandes d'image clé d'un partage.
#[derive(Debug, Default)]
pub(crate) struct KeyframeLimiter {
    /// Dernière demande envoyée.
    last_sent: Option<Instant>,
    /// Une image clé est voulue.
    pending: bool,
}

impl KeyframeLimiter {
    /// Une image clé est voulue (spectateur arrivé, image perdue).
    pub(crate) fn ask(&mut self) {
        self.pending = true;
    }

    /// Faut-il envoyer la demande à `now` ?
    pub(crate) fn is_due(&self, now: Instant) -> bool {
        self.pending
            && self
                .last_sent
                .is_none_or(|at| now.saturating_duration_since(at) >= KEYFRAME_INTERVAL)
    }

    /// La demande est partie à `now`.
    pub(crate) fn sent(&mut self, now: Instant) {
        self.pending = false;
        self.last_sent = Some(now);
    }

    /// Une image clé est arrivée : la demande en attente est servie.
    pub(crate) fn keyframe_arrived(&mut self) {
        self.pending = false;
    }

    /// La demande ne peut pas partir (le partageur ne peut pas la
    /// recevoir) : elle est abandonnée. Une image non clé qu'un spectateur
    /// ne peut pas recevoir la refera.
    pub(crate) fn cancel(&mut self) {
        self.pending = false;
    }

    /// Instant où une demande en attente pourra partir, s'il est après
    /// `now`. Une demande déjà due n'a pas d'échéance : elle part (ou est
    /// abandonnée) au prochain passage, qui ne doit pas être un réveil
    /// sans effet.
    pub(crate) fn deadline(&self, now: Instant) -> Option<Instant> {
        if !self.pending {
            return None;
        }
        self.last_sent
            .map(|at| at + KEYFRAME_INTERVAL)
            .filter(|deadline| *deadline > now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_most_one_request_per_interval() {
        let start = Instant::now();
        let mut limiter = KeyframeLimiter::default();
        assert!(!limiter.is_due(start), "rien n'est demandé");
        limiter.ask();
        assert!(limiter.is_due(start), "première demande immédiate");
        limiter.sent(start);
        assert!(!limiter.is_due(start));
        // Deux spectateurs de plus pendant l'intervalle : une seule demande,
        // à sa fin.
        limiter.ask();
        limiter.ask();
        let early = start + Duration::from_millis(499);
        assert!(!limiter.is_due(early));
        assert_eq!(limiter.deadline(early), Some(start + KEYFRAME_INTERVAL));
        let due = start + KEYFRAME_INTERVAL;
        assert!(limiter.is_due(due));
        assert_eq!(limiter.deadline(due), None, "due : pas d'échéance");
        limiter.sent(due);
        assert_eq!(limiter.deadline(due), None);
        assert!(!limiter.is_due(due + Duration::from_secs(5)));
    }

    #[test]
    fn an_arrived_keyframe_serves_the_pending_request() {
        let start = Instant::now();
        let mut limiter = KeyframeLimiter::default();
        limiter.ask();
        limiter.sent(start);
        limiter.ask();
        // L'image clé de la première demande sert tout le monde.
        limiter.keyframe_arrived();
        assert!(!limiter.is_due(start + Duration::from_secs(1)));
        assert_eq!(limiter.deadline(start), None);
    }

    /// Une demande que le partageur ne peut pas recevoir ne laisse ni
    /// demande due ni échéance passée (la tâche tournerait à vide).
    #[test]
    fn an_undeliverable_request_leaves_nothing_due() {
        let start = Instant::now();
        let mut limiter = KeyframeLimiter::default();
        limiter.ask();
        limiter.sent(start);
        limiter.ask();
        let late = start + Duration::from_secs(3);
        assert_eq!(limiter.deadline(late), None, "échéance passée");
        assert!(limiter.is_due(late));
        limiter.cancel();
        assert!(!limiter.is_due(late));
        assert_eq!(limiter.deadline(late), None);
        // Redemandée plus tard, elle repart normalement.
        limiter.ask();
        assert!(limiter.is_due(late));
    }
}
