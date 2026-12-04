//! Rythme des images capturées (fonction pure) : Windows.Graphics.Capture
//! rend une image à chaque rafraîchissement de l'écran (60, 144 Hz…) ; on
//! n'en garde qu'au rythme demandé, en moyenne exacte, sans rafale après
//! une pause (écran figé : aucune image n'arrive).

use std::time::Duration;

/// Avance tolérée sur l'échéance, en fraction de l'intervalle : une image
/// un peu en avance est gardée plutôt que d'attendre la suivante.
const EARLY_FRACTION: u32 = 4;

/// Décide quelles images garder.
#[derive(Debug, Clone, Copy)]
pub(super) struct FramePacer {
    interval: Duration,
    deadline: Option<Duration>,
}

impl FramePacer {
    /// Au plus `frame_rate` images par seconde (au moins une).
    pub(super) fn new(frame_rate: u32) -> Self {
        Self {
            interval: Duration::from_secs(1) / frame_rate.max(1),
            deadline: None,
        }
    }

    /// Garder l'image arrivée à l'instant `at` ?
    pub(super) fn admit(&mut self, at: Duration) -> bool {
        let early = self.interval / EARLY_FRACTION;
        match self.deadline {
            Some(deadline) if at + early < deadline => false,
            Some(deadline) => {
                // Après une pause, l'échéance repart de l'image gardée.
                self.deadline = Some((deadline + self.interval).max(at + self.interval - early));
                true
            }
            None => {
                self.deadline = Some(at + self.interval);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(frame_rate: u32, refresh_hz: u32, seconds: u32) -> usize {
        let mut pacer = FramePacer::new(frame_rate);
        let period = Duration::from_secs(1) / refresh_hz;
        (0..refresh_hz * seconds)
            .filter(|index| pacer.admit(period * *index))
            .count()
    }

    #[test]
    fn the_requested_rate_is_kept_whatever_the_refresh_rate() {
        for refresh in [60, 75, 120, 144, 165, 240] {
            let count = kept(30, refresh, 10);
            assert!((299..=301).contains(&count), "{refresh} Hz : {count}");
        }
        assert_eq!(kept(60, 60, 10), 600);
        // Écran plus lent que le rythme demandé : tout est gardé.
        assert_eq!(kept(60, 30, 10), 300);
    }

    #[test]
    fn no_burst_after_a_pause() {
        let mut pacer = FramePacer::new(30);
        assert!(pacer.admit(Duration::ZERO));
        // Rien pendant 5 s, puis des images à 144 Hz.
        let start = Duration::from_secs(5);
        let period = Duration::from_secs(1) / 144;
        let burst = (0..36)
            .filter(|index| pacer.admit(start + period * *index))
            .count();
        assert!(burst <= 9, "{burst}");
    }
}
