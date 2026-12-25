//! Bounds of a background image (F502). The image is read and decoded by who
//! imports it: here, only its numbers.

use thiserror::Error;

/// Greatest weight of an image one imports.
pub const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
/// Most pixels of an image one imports.
pub const MAX_IMAGE_PIXELS: u64 = 32_000_000;
/// Greatest side of the image once prepared.
pub const MAX_PREPARED_SIDE: u32 = 2_560;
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

/// Size of the prepared image: reduced to [`MAX_PREPARED_SIDE`] in the same
/// proportions, never enlarged, one pixel at least on each side.
pub fn prepared_size(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= MAX_PREPARED_SIDE {
        return (width.max(1), height.max(1));
    }
    let reduce = |side: u32| {
        let scaled = u64::from(side) * u64::from(MAX_PREPARED_SIDE);
        let rounded = (scaled + u64::from(longest) / 2) / u64::from(longest);
        // Never above the longest side, itself brought to the maximum.
        u32::try_from(rounded).map_or(MAX_PREPARED_SIDE, |side| side.max(1))
    };
    (reduce(width), reduce(height))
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
            ((2_560, 2_560), (2_560, 2_560)),
            ((5_120, 2_880), (2_560, 1_440)),
            ((2_880, 5_120), (1_440, 2_560)),
            ((2_561, 1), (2_560, 1)),
            ((32_000_000, 1), (2_560, 1)),
            ((u32::MAX, u32::MAX), (2_560, 2_560)),
            ((0, 0), (1, 1)),
        ] {
            assert_eq!(prepared_size(from.0, from.1), to, "{from:?}");
        }
    }
}
