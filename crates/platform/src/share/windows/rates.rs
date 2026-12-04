//! Débits donnés à l'encodeur (fonction pure, F121).
//!
//! Le type négocié avec le MFT garde la cadence de son ouverture : la
//! changer demande de rouvrir le MFT, donc une image clé. Or un encodeur en
//! débit constant répartit le débit par image d'après cette cadence
//! nominale (supposé, non mesuré) : à 15 images/s réelles pour 30
//! annoncées, il ne produirait que la moitié du débit visé. Le débit donné
//! est donc corrigé du rapport des cadences, pour que le débit réel reste
//! la cible quelle que soit la cadence demandée par la chaîne.

use disvoice_client_core::media::EncoderTarget;

/// Facteur de correction maximal, dans un sens comme dans l'autre (de 5 à
/// 60 images/s, il vaut au plus 12).
const MAX_CORRECTION: u64 = 16;

/// Débits à donner à l'encodeur, en bit/s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rates {
    /// Débit moyen (`AVEncCommonMeanBitRate`, `MF_MT_AVG_BITRATE`).
    pub(super) mean_bps: u32,
    /// Débit maximal (`AVEncCommonMaxBitRate`).
    pub(super) max_bps: u32,
}

impl Rates {
    /// Débits pour `target`, l'encodeur ayant été ouvert à
    /// `nominal_rate` images/s.
    pub(super) fn for_target(target: EncoderTarget, nominal_rate: u32) -> Self {
        let nominal = u64::from(nominal_rate.max(1));
        let actual = u64::from(target.frame_rate.max(1))
            .clamp(nominal.div_ceil(MAX_CORRECTION), nominal * MAX_CORRECTION);
        let corrected = |kbps: u32| {
            let bps = u64::from(kbps) * 1000 * nominal / actual;
            u32::try_from(bps).unwrap_or(u32::MAX)
        };
        let mean_bps = corrected(target.bitrate_kbps);
        Self {
            mean_bps,
            max_bps: corrected(target.max_bitrate_kbps).max(mean_bps),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(bitrate_kbps: u32, max_bitrate_kbps: u32, frame_rate: u32) -> EncoderTarget {
        EncoderTarget {
            bitrate_kbps,
            max_bitrate_kbps,
            frame_rate,
        }
    }

    #[test]
    fn the_bitrate_is_corrected_by_the_ratio_of_frame_rates() {
        // Même cadence : pas de correction.
        assert_eq!(
            Rates::for_target(target(4_000, 6_000, 30), 30),
            Rates {
                mean_bps: 4_000_000,
                max_bps: 6_000_000
            }
        );
        // Moitié moins d'images que la cadence nominale : débit doublé.
        assert_eq!(
            Rates::for_target(target(1_000, 1_500, 15), 30).mean_bps,
            2_000_000
        );
        // Deux fois plus (60 pour 30 annoncées) : débit divisé par deux.
        assert_eq!(
            Rates::for_target(target(8_000, 8_000, 60), 30).mean_bps,
            4_000_000
        );
    }

    #[test]
    fn the_correction_is_bounded_and_never_overflows() {
        let tiny = Rates::for_target(target(1_000, 1_000, 0), 60);
        // 60 / 16 arrondi au-dessus : 4 images/s au moins, facteur 15.
        assert_eq!(tiny.mean_bps, 15_000_000, "cadence nulle bornée");
        let huge = Rates::for_target(target(u32::MAX, 0, 1), 60);
        assert_eq!(huge.mean_bps, u32::MAX);
        assert!(huge.max_bps >= huge.mean_bps, "le maximal suit le moyen");
    }
}
