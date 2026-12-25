//! Size of the captured images (F121), the same rule on every system. Pure
//! computation.

use disvoice_client_core::media::{FrameSize, MAX_DIMENSION, MediaError};

/// Size of the images of a source of `source` pixels: brought within `max`
/// while keeping its proportions, never enlarged. The reduction is done on the
/// raw size: bounding each side first would distort a source larger than
/// [`MAX_DIMENSION`] (5K screen).
///
/// - A source already small enough only has its sides rounded down to an even
///   number: its pixels go out as they are, where one more step would resample
///   them and blur the text.
/// - The sides of a reduced one are rounded to the closest multiple of 4: the
///   light version is then often exactly half of it, which costs far less to
///   compute.
pub(super) fn output_size(source: (u32, u32), max: FrameSize) -> Result<FrameSize, MediaError> {
    let (width, height) = (u64::from(source.0.max(1)), u64::from(source.1.max(1)));
    let (max_width, max_height) = (u64::from(max.width()), u64::from(max.height()));
    let (width, height) = if width <= max_width && height <= max_height {
        (width & !1, height & !1)
    } else if width * max_height >= height * max_width {
        // Width is the most constrained side.
        (
            by_four(max_width, 1, max_width),
            by_four(height * max_width, width, max_height),
        )
    } else {
        (
            by_four(width * max_height, height, max_width),
            by_four(max_height, 1, max_height),
        )
    };
    // Bounded by `max`, hence by `MAX_DIMENSION`: the conversion fits.
    let side = |side: u64| u32::try_from(side).unwrap_or(MAX_DIMENSION).max(2);
    FrameSize::new(side(width), side(height))
}

/// Multiple of 4 closest to `dividend / divisor`, `max` at most.
fn by_four(dividend: u64, divisor: u64, max: u64) -> u64 {
    let closest = (dividend + 2 * divisor) / (4 * divisor) * 4;
    closest.min(max & !3)
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::LIGHT_SHARE_SIZE;

    use super::*;

    fn size(width: u32, height: u32) -> FrameSize {
        FrameSize::new(width, height).unwrap()
    }

    #[test]
    fn the_source_is_scaled_down_never_up() {
        let hd = FrameSize::FULL_HD;
        let cases = [
            ((3840, 2160), hd, hd),
            ((2560, 1440), hd, hd),
            // 5K screen and Pro Display XDR: exact 16/9, larger than 4096.
            ((5120, 2880), hd, hd),
            ((6016, 3384), hd, hd),
            ((5120, 2880), FrameSize::QUAD_HD, FrameSize::QUAD_HD),
            // 16-inch Retina: the height decides.
            ((3456, 2234), hd, size(1672, 1080)),
            // Ultra-wide and portrait.
            ((3440, 1440), hd, size(1920, 804)),
            ((1080, 1920), hd, size(608, 1080)),
            // Very narrow, very tall windows.
            ((100, 3000), hd, size(36, 1080)),
            ((3, 3000), hd, size(2, 1080)),
            ((9000, 9000), hd, size(1080, 1080)),
            // Just over the limit: never beyond it.
            ((1922, 1080), hd, size(1920, 1080)),
            ((2000, 1200), size(854, 480), size(800, 480)),
            ((2000, 1000), size(854, 480), size(852, 428)),
        ];
        for (source, max, expected) in cases {
            assert_eq!(output_size(source, max).unwrap(), expected, "{source:?}");
        }
    }

    /// No side is more than 2 pixels away from the exact proportions: beyond,
    /// the system would show it, by black edges or by stretching.
    #[test]
    fn a_reduced_source_keeps_its_proportions() {
        let max = FrameSize::FULL_HD;
        for (width, height) in (1921..4000).step_by(7).zip((1081..3000).step_by(5)) {
            let reduced = output_size((width, height), max).unwrap();
            let [width, height] = [width, height].map(f64::from);
            let scale = (1920.0 / width).min(1080.0 / height);
            for (side, exact) in [
                (reduced.width(), width * scale),
                (reduced.height(), height * scale),
            ] {
                assert!((f64::from(side) - exact).abs() <= 2.0, "{width} x {height}");
            }
        }
    }

    /// A window that fits goes out pixel for pixel: only an odd side loses one.
    #[test]
    fn a_source_small_enough_is_not_resampled() {
        for (source, (width, height)) in [
            ((1280, 720), (1280, 720)),
            ((1602, 1002), (1602, 1002)),
            ((1281, 721), (1280, 720)),
            ((801, 601), (800, 600)),
            ((1, 1), (2, 2)),
        ] {
            let kept = output_size(source, FrameSize::FULL_HD).unwrap();
            assert_eq!(kept, size(width, height), "{source:?}");
        }
    }

    /// The light version of the screens of a MacBook is exactly half of what
    /// is captured, the cheap case of the reduction.
    #[test]
    fn the_light_version_of_a_reduced_screen_is_half_of_it() {
        let light = size(LIGHT_SHARE_SIZE.0, LIGHT_SHARE_SIZE.1);
        for screen in [
            (3456, 2234),
            (3024, 1964),
            (2880, 1864),
            (2560, 1664),
            (3840, 2160),
            (3440, 1440),
        ] {
            let captured = output_size(screen, FrameSize::FULL_HD).unwrap();
            let reduced = captured.fit_within(light);
            let double = (2 * reduced.width(), 2 * reduced.height());
            assert_eq!(double, (captured.width(), captured.height()), "{screen:?}");
        }
    }
}
