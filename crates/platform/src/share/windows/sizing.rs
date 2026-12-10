//! Size of the frames sent (pure function, F121): that of the source,
//! brought within the requested size (1080p by default) while keeping its
//! proportions, never enlarged, even dimensions. A source larger
//! than what [`FrameSize`] accepts (5K screen) is reduced too.

use disvoice_client_core::media::{FrameSize, MediaError};

/// Output size for a source of `width` × `height` pixels.
pub(super) fn output_size(
    width: u32,
    height: u32,
    max: FrameSize,
) -> Result<FrameSize, MediaError> {
    let (width, height) = (u64::from(width.max(2)), u64::from(height.max(2)));
    let (max_width, max_height) = (u64::from(max.width()), u64::from(max.height()));
    let (fitted_width, fitted_height) = if width <= max_width && height <= max_height {
        (width, height)
    } else if width * max_height >= height * max_width {
        (max_width, height * max_width / width)
    } else {
        (width * max_height / height, max_height)
    };
    let even = |side: u64| (side as u32 & !1).max(2);
    FrameSize::new(even(fitted_width), even(fitted_height))
}

/// Even size of at least 2 × 2 from a size returned by the system
/// (negative or zero: 2).
pub(super) fn even_size(width: i32, height: i32) -> (u32, u32) {
    let even = |side: i32| (side.max(0).unsigned_abs() & !1).max(2);
    (even(width), even(height))
}

/// Area to convert at the top left of the captured frame: the content,
/// bounded by the system texture and by the copy texture (adopted
/// size), even dimensions.
pub(super) fn visible_region(
    content: (i32, i32),
    texture: (u32, u32),
    stage: (u32, u32),
) -> (u32, u32) {
    let (width, height) = even_size(content.0, content.1);
    let bound = |side: u32, texture: u32, stage: u32| (side.min(texture).min(stage) & !1).max(2);
    (
        bound(width, texture.0, stage.0),
        bound(height, texture.1, stage.1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_visible_region_fits_in_both_textures() {
        assert_eq!(even_size(1365, 767), (1364, 766));
        assert_eq!(even_size(-4, 0), (2, 2));
        // Window enlarged during the delay: cut at the copy.
        assert_eq!(
            visible_region((1000, 800), (1024, 1024), (900, 700)),
            (900, 700)
        );
        // Shrunk: only the content.
        assert_eq!(
            visible_region((601, 401), (900, 700), (900, 700)),
            (600, 400)
        );
        // System texture smaller than the announced content.
        assert_eq!(
            visible_region((1000, 800), (999, 640), (1000, 800)),
            (998, 640)
        );
    }

    fn size(width: u32, height: u32) -> FrameSize {
        FrameSize::new(width, height).unwrap()
    }

    #[test]
    fn sources_are_fitted_into_1080p_keeping_their_ratio() {
        let hd = FrameSize::FULL_HD;
        assert_eq!(output_size(3840, 2160, hd).unwrap(), hd);
        assert_eq!(output_size(2560, 1440, hd).unwrap(), hd);
        // Ultra-wide and portrait.
        assert_eq!(output_size(3440, 1440, hd).unwrap(), size(1920, 802));
        assert_eq!(output_size(1080, 1920, hd).unwrap(), size(606, 1080));
        // Smaller: kept, made even.
        assert_eq!(output_size(1280, 720, hd).unwrap(), size(1280, 720));
        assert_eq!(output_size(801, 601, hd).unwrap(), size(800, 600));
        // Beyond the maximum frame size (5K): reduced too.
        assert_eq!(output_size(5120, 2880, hd).unwrap(), hd);
        assert_eq!(
            output_size(5120, 2880, FrameSize::QUAD_HD).unwrap(),
            FrameSize::QUAD_HD
        );
        // Tiny.
        assert_eq!(output_size(1, 1, hd).unwrap(), size(2, 2));
    }
}
