//! Limite des requêtes au fournisseur par minute (F98), sur une fenêtre
//! glissante. Logique pure : l'heure est passée en paramètre.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::config::RequestsPerMinute;

/// Fenêtre de la limite.
const WINDOW: Duration = Duration::from_secs(60);

/// Requêtes faites dans la dernière minute.
#[derive(Debug)]
pub struct RequestLimiter {
    limit: RequestsPerMinute,
    recent: VecDeque<Instant>,
}

impl RequestLimiter {
    /// Limiteur vide.
    pub fn new(limit: RequestsPerMinute) -> Self {
        Self {
            limit,
            recent: VecDeque::new(),
        }
    }

    /// Compte une requête à `now` si la limite le permet ; sinon, rend
    /// l'attente avant la prochaine requête possible.
    pub fn try_acquire(&mut self, now: Instant) -> Result<(), Duration> {
        while let Some(&oldest) = self.recent.front() {
            if now.saturating_duration_since(oldest) >= WINDOW {
                self.recent.pop_front();
            } else {
                break;
            }
        }
        let limit = self.limit.get() as usize;
        if self.recent.len() < limit {
            self.recent.push_back(now);
            return Ok(());
        }
        let oldest = self.recent.front().copied().unwrap_or(now);
        Err(WINDOW.saturating_sub(now.saturating_duration_since(oldest)))
    }

    /// Limite par minute.
    pub fn limit(&self) -> RequestsPerMinute {
        self.limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_beyond_the_limit_wait_for_the_window() {
        let start = Instant::now();
        let mut limiter = RequestLimiter::new(RequestsPerMinute::new(2).unwrap());
        assert_eq!(limiter.try_acquire(start), Ok(()));
        assert_eq!(limiter.try_acquire(start + Duration::from_secs(10)), Ok(()));
        let refused = limiter.try_acquire(start + Duration::from_secs(20));
        assert_eq!(refused, Err(Duration::from_secs(40)));
        // Le refus ne compte pas : la première place se libère à 60 s.
        assert_eq!(limiter.try_acquire(start + Duration::from_secs(60)), Ok(()));
        assert!(
            limiter
                .try_acquire(start + Duration::from_secs(61))
                .is_err()
        );
        assert_eq!(limiter.try_acquire(start + Duration::from_secs(70)), Ok(()));
    }
}
