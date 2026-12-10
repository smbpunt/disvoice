//! Bitrates given to the encoder (pure function, F121).
//!
//! The type negotiated with the MFT keeps the frame rate it was opened with:
//! changing it requires reopening the MFT, hence a keyframe. Yet a constant
//! bitrate encoder spreads the bitrate per frame according to this nominal
//! frame rate (assumed, not measured): at 15 real frames/s for 30
//! announced, it would only produce half the target bitrate. The given bitrate
//! is therefore corrected by the ratio of the frame rates, so that the real bitrate stays
//! the target whatever the frame rate requested by the pipeline.

use disvoice_client_core::media::EncoderTarget;

/// Maximum correction factor, in either direction (from 5 to
/// 60 frames/s, it is at most 12).
const MAX_CORRECTION: u64 = 16;

/// Bitrates to give the encoder, in bit/s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rates {
    /// Mean bitrate (`AVEncCommonMeanBitRate`, `MF_MT_AVG_BITRATE`).
    pub(super) mean_bps: u32,
    /// Maximum bitrate (`AVEncCommonMaxBitRate`).
    pub(super) max_bps: u32,
}

impl Rates {
    /// Bitrates for `target`, the encoder having been opened at
    /// `nominal_rate` frames/s.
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
        // Same frame rate: no correction.
        assert_eq!(
            Rates::for_target(target(4_000, 6_000, 30), 30),
            Rates {
                mean_bps: 4_000_000,
                max_bps: 6_000_000
            }
        );
        // Half as many frames as the nominal rate: bitrate doubled.
        assert_eq!(
            Rates::for_target(target(1_000, 1_500, 15), 30).mean_bps,
            2_000_000
        );
        // Twice as many (60 for 30 announced): bitrate halved.
        assert_eq!(
            Rates::for_target(target(8_000, 8_000, 60), 30).mean_bps,
            4_000_000
        );
    }

    #[test]
    fn the_correction_is_bounded_and_never_overflows() {
        let tiny = Rates::for_target(target(1_000, 1_000, 0), 60);
        // 60 / 16 rounded up: 4 frames/s at least, factor 15.
        assert_eq!(tiny.mean_bps, 15_000_000, "bounded zero frame rate");
        let huge = Rates::for_target(target(u32::MAX, 0, 1), 60);
        assert_eq!(huge.mean_bps, u32::MAX);
        assert!(
            huge.max_bps >= huge.mean_bps,
            "the maximum follows the mean"
        );
    }
}
