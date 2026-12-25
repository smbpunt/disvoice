//! Bounds of a background image (F502). The image is read and decoded by who
//! imports it: here, only its numbers.

use thiserror::Error;

/// Greatest weight of an image one imports.
pub const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
/// Most pixels of an image one imports.
pub const MAX_IMAGE_PIXELS: u64 = 32_000_000;
/// Greatest side of the image once prepared.
pub const MAX_PREPARED_SIDE: u32 = 2_560;
/// Most pixels of the image once prepared: those of 2,560 × 1,440. A square
/// image, which would fit the side alone, takes twice the memory.
pub const MAX_PREPARED_PIXELS: u64 = 3_686_400;
/// Greatest weight of the image once prepared.
pub const MAX_PREPARED_BYTES: u64 = 1024 * 1024;

/// Why an image is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ImageProblem {
    /// No such file next to the theme, or it cannot be read.
    #[error("missing or unreadable")]
    Missing,
    /// Neither PNG, nor JPEG, nor WebP, or damaged.
    #[error("not a PNG, JPEG or WebP image")]
    NotAnImage,
    /// Above [`MAX_IMAGE_BYTES`].
    #[error("heavier than {MAX_IMAGE_BYTES} bytes")]
    TooHeavy,
    /// Above [`MAX_IMAGE_PIXELS`].
    #[error("more than {MAX_IMAGE_PIXELS} pixels")]
    TooManyPixels,
}

/// Is the weight of a file acceptable? To be asked before reading it.
pub fn check_image_weight(bytes: u64) -> Result<(), ImageProblem> {
    match bytes {
        0 => Err(ImageProblem::NotAnImage),
        1..=MAX_IMAGE_BYTES => Ok(()),
        _ => Err(ImageProblem::TooHeavy),
    }
}

/// Is the size announced by the image acceptable? To be asked before
/// decoding it.
pub fn check_image_pixels(width: u32, height: u32) -> Result<(), ImageProblem> {
    match u64::from(width) * u64::from(height) {
        0 => Err(ImageProblem::NotAnImage),
        1..=MAX_IMAGE_PIXELS => Ok(()),
        _ => Err(ImageProblem::TooManyPixels),
    }
}

/// Size of the prepared image: reduced to [`MAX_PREPARED_SIDE`] and to
/// [`MAX_PREPARED_PIXELS`] in the same proportions, never enlarged, one pixel
/// at least on each side.
pub fn prepared_size(width: u32, height: u32) -> (u32, u32) {
    let (width, height) = (width.max(1), height.max(1));
    let (longest, shortest) = (u64::from(width.max(height)), u64::from(width.min(height)));
    // Greatest longest side whose shape holds in the pixels allowed.
    let for_pixels = (MAX_PREPARED_PIXELS * longest / shortest).isqrt();
    let long = longest
        .min(u64::from(MAX_PREPARED_SIDE))
        .min(for_pixels.max(1));
    let rounded = (shortest * long + longest / 2) / longest;
    // Rounding up must not go over the pixels.
    let short = rounded.min(MAX_PREPARED_PIXELS / long).max(1);
    let side = |side: u64| u32::try_from(side).unwrap_or(MAX_PREPARED_SIDE);
    if width >= height {
        (side(long), side(short))
    } else {
        (side(short), side(long))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weight_has_a_bound() {
        assert_eq!(check_image_weight(0), Err(ImageProblem::NotAnImage));
        assert_eq!(check_image_weight(1), Ok(()));
        assert_eq!(check_image_weight(8 * 1024 * 1024), Ok(()));
        assert_eq!(
            check_image_weight(8 * 1024 * 1024 + 1),
            Err(ImageProblem::TooHeavy)
        );
        assert_eq!(check_image_weight(u64::MAX), Err(ImageProblem::TooHeavy));
    }

    #[test]
    fn the_pixels_have_a_bound() {
        assert_eq!(check_image_pixels(0, 10), Err(ImageProblem::NotAnImage));
        assert_eq!(check_image_pixels(10, 0), Err(ImageProblem::NotAnImage));
        assert_eq!(check_image_pixels(8_000, 4_000), Ok(()));
        assert_eq!(
            check_image_pixels(8_000, 4_001),
            Err(ImageProblem::TooManyPixels)
        );
        assert_eq!(
            check_image_pixels(u32::MAX, u32::MAX),
            Err(ImageProblem::TooManyPixels)
        );
    }

    #[test]
    fn a_prepared_image_fits_and_keeps_its_proportions() {
        for (from, to) in [
            ((1_920, 1_080), (1_920, 1_080)),
            ((2_560, 1_440), (2_560, 1_440)),
            // X8: held by the side alone, too many pixels.
            ((2_560, 2_560), (1_920, 1_920)),
            ((2_560, 1_441), (2_559, 1_440)),
            ((1_920, 1_920), (1_920, 1_920)),
            ((1_921, 1_921), (1_920, 1_920)),
            ((2_400, 1_800), (2_217, 1_662)),
            ((1_800, 2_400), (1_662, 2_217)),
            ((5_120, 2_880), (2_560, 1_440)),
            ((2_880, 5_120), (1_440, 2_560)),
            ((2_561, 1), (2_560, 1)),
            ((32_000_000, 1), (2_560, 1)),
            ((u32::MAX, u32::MAX), (1_920, 1_920)),
            ((0, 0), (1, 1)),
        ] {
            assert_eq!(prepared_size(from.0, from.1), to, "{from:?}");
        }
    }

    /// X8: whatever the image, the prepared one is within both bounds, in the
    /// same proportions to a pixel, and preparing it again changes nothing.
    #[test]
    fn a_prepared_image_is_within_its_side_and_its_pixels() {
        let sides = [1, 7, 639, 1_440, 1_919, 1_921, 2_559, 2_561, 4_000, 7_999];
        for width in sides {
            for height in sides {
                let (w, h) = prepared_size(width, height);
                let pixels = u64::from(w) * u64::from(h);
                assert!(w <= width && h <= height, "{width} × {height}");
                assert!(w.max(h) <= MAX_PREPARED_SIDE, "{width} × {height}");
                assert!(pixels <= MAX_PREPARED_PIXELS, "{width} × {height}");
                assert_eq!(prepared_size(w, h), (w, h), "{width} × {height}");
                let scale = f64::from(w.max(h)) / f64::from(width.max(height));
                for (side, from) in [(w, width), (h, height)] {
                    let exact = (f64::from(from) * scale).max(1.0);
                    assert!((f64::from(side) - exact).abs() <= 1.0, "{width} × {height}");
                }
            }
        }
    }
}
