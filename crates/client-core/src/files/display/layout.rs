//! Box a thumbnail reserves in the thread before it is loaded (F240), from
//! the dimensions the sender announced. Those are never trusted: the box
//! is bounded whatever they say, and the thumbnail is drawn inside it,
//! proportions kept. The thread does not jump when it arrives.

/// Longest side of the box, in points (T75: thumbnails of 400 px).
pub const THUMBNAIL_BOX: u32 = 400;

/// Shortest side of the box, so that a 1 × 30,000 image stays visible.
const SHORTEST_SIDE: u32 = 40;

/// Longest side of the box of a thumbnail in a link preview card, in
/// points (F384): beside the text, it stays discreet.
const CARD_THUMBNAIL_BOX: u32 = 80;

/// Shortest side of the box of a card's thumbnail.
const CARD_SHORTEST_SIDE: u32 = 20;

/// Width and height reserved for a picture of `width` × `height` pixels:
/// at most 400 on the longest side, never enlarged, proportions kept,
/// each side between 40 and 400.
pub fn thumbnail_box(width: u64, height: u64) -> (u32, u32) {
    boxed((width, height), THUMBNAIL_BOX, SHORTEST_SIDE)
}

/// Width and height reserved in a link preview card for a thumbnail
/// announced at `width` × `height` pixels: at most 80 on the longest side,
/// proportions kept, each side between 20 and 80.
pub fn card_thumbnail_box(width: u64, height: u64) -> (u32, u32) {
    boxed((width, height), CARD_THUMBNAIL_BOX, CARD_SHORTEST_SIDE)
}

fn boxed((width, height): (u64, u64), longest_side: u32, shortest_side: u32) -> (u32, u32) {
    let (width, height) = (u128::from(width.max(1)), u128::from(height.max(1)));
    let longest = width.max(height);
    let target = longest.min(u128::from(longest_side));
    let scale = |side: u128| -> u32 {
        let scaled = (side * target + longest / 2) / longest;
        u32::try_from(scaled)
            .unwrap_or(longest_side)
            .clamp(shortest_side, longest_side)
    };
    (scale(width), scale(height))
}

/// Where the viewer draws a picture of `width` × `height` pixels in a
/// stage of `stage` points (F242): at its size, or reduced to fit,
/// proportions kept, centred. Returns its offset and size in the stage,
/// so that a click beside it closes the viewer. A stage with a negative
/// side (a window smaller than the viewer's margins) counts as empty.
pub fn fitted(width: u64, height: u64, stage: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    let stage = (stage.0.max(0.0), stage.1.max(0.0));
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let scale = (stage.0 / width).min(stage.1 / height).clamp(0.0, 1.0);
    let size = (width * scale, height * scale);
    let offset = ((stage.0 - size.0) / 2.0, (stage.1 - size.1) / 2.0);
    (offset, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_fits_in_400_proportions_kept() {
        assert_eq!(thumbnail_box(2_560, 1_600), (400, 250));
        assert_eq!(thumbnail_box(1_080, 1_920), (225, 400));
    }

    /// The thumbnail of a card keeps its proportions in 80 points at most.
    #[test]
    fn a_card_thumbnail_fits_in_80() {
        assert_eq!(card_thumbnail_box(400, 400), (80, 80));
        assert_eq!(card_thumbnail_box(400, 210), (80, 42));
        assert_eq!(card_thumbnail_box(400, 1), (80, 20));
        assert_eq!(card_thumbnail_box(16, 16), (20, 20));
    }

    /// The viewer shows a small picture at its size, a large one reduced,
    /// centred both ways.
    #[test]
    fn the_viewer_fits_and_centres_a_picture() {
        assert_eq!(
            fitted(200, 100, (800.0, 600.0)),
            ((300.0, 250.0), (200.0, 100.0))
        );
        assert_eq!(
            fitted(1_600, 400, (800.0, 600.0)),
            ((0.0, 200.0), (800.0, 200.0))
        );
        assert_eq!(fitted(0, 0, (10.0, 10.0)), ((4.5, 4.5), (1.0, 1.0)));
    }

    /// A stage squeezed below nothing draws nothing, at its origin.
    #[test]
    fn a_negative_stage_counts_as_empty() {
        assert_eq!(
            fitted(1_920, 2_560, (-50.0, 300.0)),
            ((0.0, 150.0), (0.0, 0.0))
        );
    }

    #[test]
    fn a_small_picture_is_not_enlarged() {
        assert_eq!(thumbnail_box(120, 90), (120, 90));
    }

    /// Announced dimensions are not trusted: whatever they say, the box
    /// stays between 40 and 400 on each side.
    #[test]
    fn the_box_is_bounded_whatever_is_announced() {
        assert_eq!(thumbnail_box(1, 32_767), (40, 400));
        assert_eq!(thumbnail_box(32_767, 32_767), (400, 400));
        assert_eq!(thumbnail_box(0, 0), (40, 40));
        assert_eq!(thumbnail_box(u64::MAX, 3), (400, 40));
        assert_eq!(thumbnail_box(3, 2), (40, 40));
    }
}
