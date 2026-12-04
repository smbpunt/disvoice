//! Débit d'un partage plafonné par le réglage du serveur (F125) : logique
//! pure. Les images du partageur au-delà du plafond sont ignorées, comme la
//! cadence audio : une image passe si elle tient entière dans une seconde
//! de plafond (la rafale), dette des précédentes comprise. Une image plus
//! grosse qu'une seconde de plafond ne passe donc jamais. Le son du
//! partage, borné à part (taille et cadence), compte dans la même dette
//! mais n'est jamais ignoré à ce titre : c'est l'image qui cède.

use std::time::Instant;

use disvoice_protocol::VideoBitrate;

use crate::throttle::{Throttle, ThrottlePolicy};

/// Octets par seconde pour un débit en kbit/s.
const BYTES_PER_KBIT: u32 = 1000 / 8;

/// Débit permis à un partage.
#[derive(Debug)]
pub(crate) struct ShareBudget {
    bytes: Throttle,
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
        }
    }

    /// Accepte une image de `bytes` octets reçue à `now` si elle tient dans
    /// le plafond ; une image refusée ne compte pas.
    pub(crate) fn admit(&mut self, bytes: usize, now: Instant) -> bool {
        u32::try_from(bytes).is_ok_and(|count| self.bytes.try_admit_many(now, count))
    }

    /// Compte une trame de son relayée, sans jamais la refuser.
    pub(crate) fn charge(&mut self, bytes: usize, now: Instant) {
        self.bytes
            .charge(now, u32::try_from(bytes).unwrap_or(u32::MAX));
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
    /// moyenne, plus une seconde de rafale au plus.
    #[test]
    fn a_share_over_the_cap_is_held_to_it() {
        let got = accepted(2000, 8000, 10);
        let cap_bytes = u64::from(2000 * BYTES_PER_KBIT);
        assert!(got <= cap_bytes * 11, "{got}");
        assert!(got >= cap_bytes * 9, "{got}");
    }

    /// La rafale est d'une seconde de plafond, dette comprise : une image
    /// qui la ferait dépasser est refusée.
    #[test]
    fn debt_and_frame_never_exceed_one_second_of_cap() {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::from_kbps(1000).unwrap(), start);
        assert!(budget.admit(100_000, start));
        assert!(!budget.admit(30_000, start));
        assert!(budget.admit(25_000, start));
        // 40 ms plus tard, 5 000 octets sont remboursés.
        assert!(!budget.admit(5_001, start + Duration::from_millis(40)));
        assert!(budget.admit(5_000, start + Duration::from_millis(40)));
    }

    /// Le son compte dans la dette sans jamais être refusé.
    #[test]
    fn share_sound_is_charged_never_refused() {
        let start = Instant::now();
        let mut budget = ShareBudget::new(VideoBitrate::from_kbps(1000).unwrap(), start);
        assert!(budget.admit(125_000, start));
        budget.charge(1_275, start);
        assert!(!budget.admit(1, start + Duration::from_millis(10)));
        // 1 275 + 1 octets de dette remboursés en 10,208 ms.
        assert!(budget.admit(1, start + Duration::from_millis(11)));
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
