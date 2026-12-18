//! The thumbnail of the first frame of a GIF, without disk: its format,
//! its size and the dimensions announced, from built GIFs read from memory.

use std::io::Cursor;

use image::RgbaImage;

use super::super::test_gifs::{Patch, gif, indexed};
use super::*;

fn preview_of(bytes: &[u8]) -> Result<Preview, Unusable> {
    preview(Cursor::new(bytes))
}

fn sides(preview: &Preview) -> (u64, u64) {
    (preview.width.get(), preview.height.get())
}

/// The thumbnail decoded again.
fn decoded(preview: &Preview) -> RgbaImage {
    image::load_from_memory(&preview.bytes).unwrap().to_rgba8()
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

/// F274: an opaque GIF gives a JPEG of its first frame, at its size when
/// it is small, with its own dimensions.
#[test]
fn an_opaque_gif_gives_a_jpeg_of_its_first_frame() {
    let bytes = gif(
        (64, 48),
        &[Patch::full(64, 48, RED), Patch::full(64, 48, BLUE)],
    );
    let preview = preview_of(&bytes).unwrap();
    assert_eq!(sides(&preview), (64, 48));
    assert!(preview.bytes.starts_with(&[0xFF, 0xD8, 0xFF]), "a JPEG");
    let thumbnail = decoded(&preview);
    assert_eq!(thumbnail.dimensions(), (64, 48));
    let [r, g, b, a] = thumbnail.get_pixel(32, 24).0;
    assert!(
        r > 200 && g < 60 && b < 60 && a == 255,
        "the first frame, red"
    );
}

/// F274: a large non-square GIF keeps its dimensions; its thumbnail is
/// 400 px on its longest side, proportions kept.
#[test]
fn a_large_wide_gif_keeps_its_dimensions_and_aspect() {
    let bytes = gif((1000, 250), &[Patch::full(1000, 250, BLUE)]);
    let preview = preview_of(&bytes).unwrap();
    assert_eq!(sides(&preview), (1000, 250));
    assert_eq!(decoded(&preview).dimensions(), (400, 100));
    assert!(preview.bytes.len() as u64 <= MAX_THUMBNAIL_BYTES);
}

/// F274: a first frame smaller than the logical screen is laid at its
/// offset; the rest of the screen is transparent, so the thumbnail is a
/// PNG of the whole screen.
#[test]
fn a_first_frame_with_an_offset_is_composed_on_the_screen() {
    let patch = Patch {
        left: 10,
        top: 2,
        width: 5,
        height: 5,
        rgba: GREEN,
    };
    let preview = preview_of(&gif((20, 10), &[patch])).unwrap();
    assert_eq!(sides(&preview), (20, 10));
    assert!(preview.bytes.starts_with(b"\x89PNG"), "a PNG");
    let thumbnail = decoded(&preview);
    assert_eq!(thumbnail.dimensions(), (20, 10));
    assert_eq!(thumbnail.get_pixel(12, 4).0, GREEN);
    assert_eq!(thumbnail.get_pixel(0, 0).0[3], 0, "outside the frame");
    assert_eq!(thumbnail.get_pixel(19, 9).0[3], 0, "outside the frame");
}

/// F274: transparent pixels stay transparent: a PNG.
#[test]
fn a_transparent_gif_gives_a_png() {
    let preview = preview_of(&gif((30, 30), &[Patch::full(30, 30, CLEAR)])).unwrap();
    assert!(preview.bytes.starts_with(b"\x89PNG"));
    let thumbnail = decoded(&preview);
    assert_eq!(thumbnail.dimensions(), (30, 30));
    assert_eq!(thumbnail.get_pixel(15, 15).0[3], 0);
}

#[test]
fn a_one_pixel_gif_gives_a_one_pixel_thumbnail() {
    let preview = preview_of(&gif((1, 1), &[Patch::full(1, 1, RED)])).unwrap();
    assert_eq!(sides(&preview), (1, 1));
    assert_eq!(decoded(&preview).dimensions(), (1, 1));
}

/// F274: a GIF that cannot be read, or above the cap, has no preview.
#[test]
fn an_unusable_gif_has_no_preview() {
    let result = preview_of(b"GIF89achat");
    assert!(matches!(result, Err(Unusable::Unreadable(_))), "{result:?}");
    let over = gif((8_193, 1), &[Patch::full(1, 1, RED)]);
    let refused = Unusable::Dimensions {
        width: 8_193,
        height: 1,
    };
    assert_eq!(preview_of(&over), Err(refused));
}

#[test]
fn fit_keeps_proportions_and_never_enlarges() {
    assert_eq!(fit(800, 600, 400), (400, 300));
    assert_eq!(fit(300, 200, 400), (300, 200));
    assert_eq!(fit(10_000, 1, 400), (400, 1));
    assert_eq!(fit(1, 8_192, 400), (1, 400));
}

/// A GIF at the cap, its first frame filling its screen, is decoded.
#[test]
fn a_gif_at_the_cap_is_decoded() {
    let (width, height) = (4_096_u16, 2_048_u16);
    let frame = gif::Frame {
        width,
        height,
        buffer: vec![0; usize::from(width) * usize::from(height)].into(),
        ..gif::Frame::default()
    };
    let out = indexed((width, height), &[0, 0, 255], &[frame]);
    let preview = preview_of(&out).unwrap();
    assert_eq!(sides(&preview), (4_096, 2_048));
    assert_eq!(decoded(&preview).dimensions(), (400, 200));
}
