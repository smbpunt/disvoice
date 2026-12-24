//! Still picture of a listed screen or window (F451, F452), without any
//! capture session, hence without the yellow border:
//!
//! - screen: reduced copy of its part of the desktop;
//! - window: `PrintWindow`, which has the window drawn by its application
//!   and waits for it, hence [`Patient`]; then reduced;
//! - window that cannot be drawn: icon of its executable, read without
//!   asking the window anything.
//!
//! Sizes and pixels are pure functions; the system calls are in
//! `thumbnail/draw.rs`.

#[cfg(windows)]
mod draw;
#[cfg(all(test, windows))]
mod tests;

#[cfg(windows)]
pub(crate) use platform::picture;

/// Rectangle: left, top, right, bottom, in pixels.
type Edges = (i32, i32, i32, i32);

/// Size of the thumbnail of a `width` × `height` source within `limit`:
/// proportions kept, never enlarged, never empty.
fn thumbnail_size((width, height): (u32, u32), limit: (u32, u32)) -> (u32, u32) {
    let (wide, high) = (u64::from(width.max(1)), u64::from(height.max(1)));
    let (max_wide, max_high) = (u64::from(limit.0), u64::from(limit.1));
    let (wide, high) = if wide <= max_wide && high <= max_high {
        (wide, high)
    } else if wide * max_high >= high * max_wide {
        (max_wide, high * max_wide / wide)
    } else {
        (wide * max_high / high, max_high)
    };
    // Bounded by the source or by `limit`: the conversions fit.
    (wide.max(1) as u32, high.max(1) as u32)
}

/// Part of a window's drawing, `drawn` in size, that is visible: its
/// rectangle includes invisible borders, around the frame the system shows.
/// A window that ignores the scale of its screen draws itself smaller than
/// it is shown. Left, top, width and height in the drawing.
fn visible_part(window: Edges, frame: Edges, drawn: (u32, u32)) -> (i32, i32, i32, i32) {
    let shown = (
        i64::from(window.2) - i64::from(window.0),
        i64::from(window.3) - i64::from(window.1),
    );
    let (left, top, width, height) = shown_part(window, frame);
    let scale = |value: i32, shown: i64, drawn: u32| {
        // At most `drawn`, bounded by the canvas: the conversion fits.
        (i64::from(value) * i64::from(drawn) / shown.max(1)) as i32
    };
    (
        scale(left, shown.0, drawn.0),
        scale(top, shown.1, drawn.1),
        scale(width, shown.0, drawn.0).max(1),
        scale(height, shown.1, drawn.1).max(1),
    )
}

/// Part of `window` inside `frame`, from its top left; the whole window if
/// the frame makes no sense.
fn shown_part(window: Edges, frame: Edges) -> (i32, i32, i32, i32) {
    let left = frame.0.max(window.0);
    let top = frame.1.max(window.1);
    let right = frame.2.min(window.2);
    let bottom = frame.3.min(window.3);
    if left < right && top < bottom {
        (left - window.0, top - window.1, right - left, bottom - top)
    } else {
        (0, 0, window.2 - window.0, window.3 - window.1)
    }
}

/// GDI leaves the fourth byte of a pixel at anything: makes them opaque.
fn make_opaque(bgra: &mut [u8]) {
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
}

/// Pixels of an icon drawn over nothing: GDI gives colours multiplied by
/// their transparency, turned back into plain ones. An old icon without
/// transparency leaves it at zero everywhere: it is shown on black, so that
/// its black parts do not vanish.
fn restore_icon(bgra: &mut [u8]) {
    if bgra.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
        return make_opaque(bgra);
    }
    for [blue, green, red, alpha] in bgra.as_chunks_mut::<4>().0 {
        let alpha = u32::from(*alpha);
        if alpha == 0 {
            continue;
        }
        for colour in [blue, green, red] {
            *colour = (u32::from(*colour) * 255 / alpha).min(255) as u8;
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::time::Duration;

    use disvoice_client_core::media::{SourceKey, SourcePicture};

    use super::super::patient::Patient;
    use super::super::picker::{self, Identity};
    use super::draw;

    /// Time given to a window to draw itself: enough for a slow one, and
    /// lost only once for a frozen one ([`Patient`]).
    const PATIENCE: Duration = Duration::from_secs(1);

    /// Picture of a source as it is now; blocks for [`PATIENCE`] at most,
    /// apart from the drawing itself.
    pub(crate) fn picture(drawings: &Patient, source: SourceKey) -> SourcePicture {
        match picker::identity(source) {
            Identity::Screen => picker::find_monitor(picker::monitors(), source)
                .and_then(|monitor| draw::screen(&monitor))
                .map_or(SourcePicture::Missing, SourcePicture::Thumbnail),
            Identity::Window { hwnd, pid } => {
                if !picker::window_exists(hwnd, pid) {
                    return SourcePicture::Missing;
                }
                let drawn = drawings.run(source, PATIENCE, move || draw::window(hwnd));
                match drawn.flatten() {
                    Some(image) => SourcePicture::Thumbnail(image),
                    None => draw::icon(pid).map_or(SourcePicture::Missing, SourcePicture::Icon),
                }
            }
        }
    }
}

#[cfg(test)]
mod pure_tests {
    use disvoice_client_core::media::THUMBNAIL_BOX;

    use super::*;

    #[test]
    fn thumbnails_fit_the_box_and_keep_their_ratio() {
        let cases = [
            ((1920, 1080), (480, 270)),
            ((3440, 1440), (480, 200)),
            ((1080, 1920), (151, 270)),
            ((200, 100), (200, 100)),
            ((60_000, 1), (480, 1)),
            ((0, 0), (1, 1)),
            ((u32::MAX, u32::MAX), (270, 270)),
        ];
        for (source, expected) in cases {
            assert_eq!(
                thumbnail_size(source, THUMBNAIL_BOX),
                expected,
                "{source:?}"
            );
        }
    }

    #[test]
    fn the_invisible_borders_of_a_window_are_cut() {
        let window = (100, 100, 900, 700);
        let part = |frame| visible_part(window, frame, (800, 600));
        assert_eq!(part((107, 100, 893, 693)), (7, 0, 786, 593));
        assert_eq!(part(window), (0, 0, 800, 600));
        // Never outside the drawing, never empty.
        assert_eq!(part((0, 0, 2000, 2000)), (0, 0, 800, 600));
        assert_eq!(part((0, 0, 0, 0)), (0, 0, 800, 600));
        assert_eq!(visible_part((0, 0, 0, 0), (0, 0, 0, 0), (1, 1)).2, 1);
    }

    /// Screen at 150 %: the window is shown larger than it draws itself.
    #[test]
    fn a_window_that_ignores_the_scale_is_cut_in_its_own_pixels() {
        let window = (0, 0, 1200, 900);
        let frame = (12, 0, 1188, 888);
        assert_eq!(visible_part(window, frame, (800, 600)), (8, 0, 784, 592));
    }

    #[test]
    fn pixels_come_out_with_plain_colours_and_the_right_transparency() {
        let mut copied = [1, 2, 3, 0, 4, 5, 6, 9];
        make_opaque(&mut copied);
        assert_eq!(copied, [1, 2, 3, 255, 4, 5, 6, 255]);
        let mut icon = [50, 0, 100, 128, 0, 0, 0, 0, 9, 8, 7, 255];
        restore_icon(&mut icon);
        assert_eq!(icon, [99, 0, 199, 128, 0, 0, 0, 0, 9, 8, 7, 255]);
        let mut old = [1, 2, 3, 0, 0, 0, 0, 0];
        restore_icon(&mut old);
        assert_eq!(old, [1, 2, 3, 255, 0, 0, 0, 255]);
    }
}
