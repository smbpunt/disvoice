//! The first frame of built GIFs composed on their screen, read from
//! memory: offsets, palettes, transparency, interlacing, what lies after
//! the first frame, and the bounds decided before any pixel.

use std::io::Cursor;

use super::super::test_gifs::{Patch, announcing, gif, indexed, with_xmp};
use super::*;

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

fn composed(bytes: &[u8]) -> Result<Screen, Unusable> {
    first_frame(Cursor::new(bytes))
}

fn pixel(screen: &Screen, x: u32, y: u32) -> [u8; 4] {
    screen.image.get_pixel(x, y).0
}

/// An indexed frame of these sides at the origin, its pixels `indices`.
fn frame(width: u16, height: u16, indices: Vec<u8>) -> gif::Frame<'static> {
    gif::Frame {
        width,
        height,
        buffer: indices.into(),
        ..gif::Frame::default()
    }
}

/// F274: a frame smaller than the screen is laid at its offset, the rest
/// of the screen transparent; the part outside the screen is cut off.
#[test]
fn a_first_frame_is_laid_at_its_offset_and_cut_to_the_screen() {
    let inside = Patch {
        left: 10,
        top: 2,
        width: 5,
        height: 5,
        rgba: GREEN,
    };
    let screen = composed(&gif((20, 10), &[inside])).unwrap();
    assert_eq!(screen.image.dimensions(), (20, 10));
    assert_eq!(pixel(&screen, 12, 4), GREEN);
    assert_eq!(pixel(&screen, 9, 4)[3], 0, "left of the frame");
    assert_eq!(pixel(&screen, 0, 0)[3], 0);
    let across = Patch {
        left: 15,
        top: 8,
        width: 10,
        height: 10,
        rgba: GREEN,
    };
    let screen = composed(&gif((20, 10), &[across])).unwrap();
    assert_eq!(screen.image.dimensions(), (20, 10));
    assert_eq!(pixel(&screen, 19, 9), GREEN);
    assert_eq!(pixel(&screen, 14, 9)[3], 0);
}

/// F274: an offset frame needs its own buffer besides the screen: the
/// reviewer's 3000 × 2000 screen with a 2999-wide frame at `left` 1 is
/// decoded whole.
#[test]
fn an_offset_frame_is_laid_on_a_large_screen() {
    let mut near = frame(2_999, 2_000, vec![0; 2_999 * 2_000]);
    near.left = 1;
    let screen = composed(&indexed((3_000, 2_000), &[0, 0, 255], &[near])).unwrap();
    assert_eq!(pixel(&screen, 0, 0)[3], 0);
    assert_eq!(pixel(&screen, 1, 0), BLUE);
    assert_eq!(pixel(&screen, 2_999, 1_999), BLUE);
}

/// F274: on a screen at the cap, an offset frame just within the memory
/// bound is decoded; one row more and it falls back, before any pixel.
#[test]
fn an_offset_frame_is_decoded_up_to_the_memory_bound() {
    let screen = (4_096, 2_048);
    let mut under = frame(4_095, 1_638, vec![0; 4_095 * 1_638]);
    under.left = 1;
    let decoded = composed(&indexed(screen, &[0, 0, 255], &[under])).unwrap();
    assert_eq!(pixel(&decoded, 4_095, 1_637), BLUE);
    assert_eq!(pixel(&decoded, 0, 0)[3], 0);
    let over = composed(&announcing(screen, (4_095, 1_639))).err();
    assert!(matches!(over, Some(Unusable::Memory(_))), "{over:?}");
}

/// F274: a frame far larger than its screen, or above the cap, falls back
/// before any pixel.
#[test]
fn a_frame_above_the_cap_is_not_decoded() {
    let over = Unusable::Dimensions {
        width: 4_096,
        height: 2_049,
    };
    let result = composed(&announcing((100, 100), (4_096, 2_049))).err();
    assert_eq!(result, Some(over));
    let huge = Unusable::Dimensions {
        width: 65_535,
        height: 65_535,
    };
    let result = composed(&announcing((10, 10), (65_535, 65_535))).err();
    assert_eq!(result, Some(huge));
}

#[test]
fn the_memory_of_a_decoding_counts_screen_frame_and_indices() {
    let at = |left, width, height| Placement {
        left,
        top: 0,
        width,
        height,
    };
    let full = affordable((4_096, 2_048), at(0, 4_096, 2_048));
    assert_eq!(full, Ok(MAX_DECODED_BYTES + 4_096 * 2_048));
    let under = affordable((4_096, 2_048), at(1, 4_095, 1_638));
    assert!(under.is_ok_and(|bytes| bytes <= MAX_DECODER_BYTES));
    let over = affordable((4_096, 2_048), at(1, 4_095, 1_639));
    assert!(matches!(over, Err(Unusable::Memory(_))));
    assert!(affordable((10, 10), at(0, 5, 5)).is_ok());
}

/// F274: the rows of an interlaced frame are put back in place.
#[test]
fn an_interlaced_frame_is_put_back_in_order() {
    let rows = 10_u8;
    let palette: Vec<u8> = (0..rows).flat_map(|row| [row * 20, 0, 0]).collect();
    // Rows as an interlaced GIF stores them: every 8th from 0, every 8th
    // from 4, every 4th from 2, every other one from 1.
    let order = [0_u8, 8, 4, 2, 6, 1, 3, 5, 7, 9];
    let indices: Vec<u8> = order.iter().flat_map(|&row| [row, row]).collect();
    let mut interlaced = frame(2, u16::from(rows), indices);
    interlaced.interlaced = true;
    let screen = composed(&indexed((2, 10), &palette, &[interlaced])).unwrap();
    for row in 0..u32::from(rows) {
        assert_eq!(pixel(&screen, 1, row), [row as u8 * 20, 0, 0, 255], "{row}");
    }
}

/// F274: a local palette wins over the global one; a transparent index
/// inside an opaque frame leaves those pixels transparent.
#[test]
fn local_palette_and_transparent_index_are_kept() {
    let mut local = frame(2, 1, vec![0, 1]);
    local.palette = Some(vec![0, 255, 0, 0, 0, 255]);
    let screen = composed(&indexed((2, 1), &[0, 0, 0, 9, 9, 9], &[local])).unwrap();
    assert_eq!([pixel(&screen, 0, 0), pixel(&screen, 1, 0)], [GREEN, BLUE]);
    let mut holes = frame(4, 1, vec![0, 1, 0, 1]);
    holes.transparent = Some(1);
    let screen = composed(&indexed((4, 1), &[255, 0, 0, 0, 0, 255], &[holes])).unwrap();
    assert_eq!(pixel(&screen, 0, 0), RED);
    assert_eq!(pixel(&screen, 1, 0)[3], 0);
    assert_eq!(pixel(&screen, 2, 0), RED);
}

/// F274: nothing after the first frame is read: a second frame cut short
/// or replaced by garbage does not matter.
#[test]
fn what_follows_the_first_frame_is_not_read() {
    let one = gif((8, 8), &[Patch::full(8, 8, RED)]);
    let two = gif((8, 8), &[Patch::full(8, 8, RED), Patch::full(8, 8, BLUE)]);
    // Without the trailer, `one` is where the second frame starts.
    let first_end = one.len() - 1;
    let cut = composed(&two[..first_end + 5]).unwrap();
    assert_eq!(pixel(&cut, 4, 4), RED);
    let mut garbage = two[..first_end].to_vec();
    garbage.extend_from_slice(&[0xFF; 64]);
    assert_eq!(pixel(&composed(&garbage).unwrap(), 4, 4), RED);
}

/// F274: a GIF cut in its first frame, or with nothing after its
/// signature, or without any frame, is unreadable.
#[test]
fn a_truncated_or_corrupt_gif_is_unreadable() {
    let bytes = gif((64, 48), &[Patch::full(64, 48, RED)]);
    for cut in [6, 13, 40, bytes.len() / 2] {
        let result = composed(&bytes[..cut]).err();
        assert!(
            matches!(result, Some(Unusable::Unreadable(_))),
            "cut at {cut}: {result:?}"
        );
    }
    let result = composed(b"GIF89achat").err();
    assert!(
        matches!(result, Some(Unusable::Unreadable(_))),
        "{result:?}"
    );
    // A header, a screen of 4 × 4 with a palette of 2 colours, the trailer.
    let mut empty = b"GIF89a\x04\x00\x04\x00\x80\x00\x00".to_vec();
    empty.extend_from_slice(&[0, 0, 0, 0xFF, 0xFF, 0xFF, 0x3B]);
    let result = composed(&empty).err();
    assert!(
        matches!(result, Some(Unusable::Unreadable(_))),
        "{result:?}"
    );
}

/// F274: the screen is checked on the header, before any pixel.
#[test]
fn a_screen_above_the_cap_is_not_decoded() {
    let over_side = Unusable::Dimensions {
        width: 8_193,
        height: 1,
    };
    assert_eq!(
        composed(&announcing((8_193, 1), (1, 1))).err(),
        Some(over_side)
    );
    let over_bytes = Unusable::Dimensions {
        width: 4_096,
        height: 2_049,
    };
    let result = composed(&announcing((4_096, 2_049), (1, 1))).err();
    assert_eq!(result, Some(over_bytes));
}

/// F274: metadata the decoder keeps is bounded: above 1 MiB of XMP, the
/// GIF is too large; below, it is read.
#[test]
fn metadata_above_its_bound_is_refused() {
    assert_eq!(
        composed(&with_xmp(1_100_000)).err(),
        Some(Unusable::TooLarge)
    );
    assert_eq!(pixel(&composed(&with_xmp(10_000)).unwrap(), 0, 0), RED);
}

#[test]
fn the_cap_bounds_each_side_and_the_pixels() {
    assert!(decodable(1, 1).is_ok());
    assert!(decodable(8_192, 1_024).is_ok());
    assert!(decodable(4_096, 2_048).is_ok());
    assert!(decodable(8_192, 1_025).is_err());
    assert!(decodable(4_096, 2_049).is_err());
    assert!(decodable(8_193, 1).is_err());
    assert!(decodable(1, 8_193).is_err());
    assert!(decodable(0, 10).is_err());
    assert!(decodable(10, 0).is_err());
    assert!(decodable(u32::MAX, u32::MAX).is_err());
}
