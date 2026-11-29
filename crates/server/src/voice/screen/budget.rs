//! Débit d'un partage plafonné par le réglage du serveur (F125) : logique
//! pure. Les octets reçus du partageur (images et son) au-delà du plafond
//! sont ignorés, comme la cadence audio : une seconde de débit en rafale
//! (une image clé), puis le plafond en moyenne. Une trame plus grosse
//! qu'une seconde de plafond est toujours ignorée.

use std::time::Instant;

use disvoice_protocol::VideoBitrate;

use crate::throttle::{Throttle, ThrottlePolicy};

/// Octets par seconde pour un débit en kbit/s.
const BYTES_PER_KBIT: u32 = 1000 / 8;

/// Débit permis à un partage.
#[derive(Debug)]
pub(crate) struct ShareBudget {
    bytes: Throttle,
    /// Octets d'une seconde au plafond : taille maximale d'une trame.
    per_second: u32,
}

impl ShareBudget {
    /// Budget plein à `now`, au plafond `cap`.
    pub(crate) fn new(cap: VideoBitrate, now: Instant) -> Self {
        let per_second = cap.kbps().saturating_mul(BYTES_PER_KBIT);
        let policy = ThrottlePolicy {
            burst: per_second,
            per_second,
        };
        Self {
            bytes: Throttle::new(policy, now),
            per_second,
        }
    }

    /// Accepte une trame de `bytes` octets reçue à `now` si le partage est
    /// sous son plafond ; une trame refusée ne compte pas.
    pub(crate) fn admit(&mut self, bytes: usize, now: Instant) -> bool {
        match u32::try_from(bytes) {
            Ok(count) if count <= self.per_second => self.bytes.try_admit_many(now, count),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Octets acceptés d'un flot de `kbps` pendant `seconds`, en images de
    /// 30 par seconde, sous le plafond `cap`.
    fn accepted(cap: u32, kbps: u32, seconds: u32) -> u64 {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::from_kbps(cap).unwrap(), start);
        let frame = usize::try_from(kbps * BYTES_PER_KBIT / 30).unwrap();
        (0..seconds * 30)
            .filter(|index| {
                let now = start + Duration::from_secs(1) * *index / 30;
                budget.admit(frame, now)
            })
            .map(|_| frame as u64)
            .sum()
    }

    /// F125 : un partage sous le plafond passe en entier.
    #[test]
    fn a_share_under_the_cap_passes_whole() {
        let sent = u64::from(6000 * BYTES_PER_KBIT) * 10;
        assert_eq!(accepted(8000, 6000, 10), sent);
    }

    /// F125 : au-dessus, le surplus est ignoré ; il reste le plafond en
    /// moyenne, plus une seconde de rafale.
    #[test]
    fn a_share_over_the_cap_is_held_to_it() {
        let got = accepted(2000, 8000, 10);
        let cap_bytes = u64::from(2000 * BYTES_PER_KBIT);
        assert!(got <= cap_bytes * 11 + 40_000, "{got}");
        assert!(got >= cap_bytes * 9, "{got}");
    }

    /// Une image clé (grosse trame isolée) tient dans la rafale.
    #[test]
    fn a_keyframe_fits_in_the_burst() {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::DEFAULT, start);
        assert!(budget.admit(400_000, start));
        assert!(budget.admit(25_000, start + Duration::from_millis(33)));
    }

    /// Une trame plus grosse qu'une seconde de plafond ne passe jamais.
    #[test]
    fn a_frame_over_one_second_of_cap_is_refused() {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::from_kbps(1000).unwrap(), start);
        assert!(!budget.admit(125_001, start));
        assert!(budget.admit(125_000, start));
    }
}
