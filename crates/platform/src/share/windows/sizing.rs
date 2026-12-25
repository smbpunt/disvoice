//! Sizes of the captured texture and of the area read in it (pure
//! functions). That of the images sent is in
//! [`output_size`](super::super::output_size).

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
}
