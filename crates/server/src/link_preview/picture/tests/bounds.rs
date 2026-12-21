//! F412: the sides and the decoded size are read in the header and
//! bounded before any pixel. A refusal comes from `check`, which alone
//! builds what `decode` takes: a refused picture is never decoded.

use image::{ColorType, ImageFormat, RgbImage};

use super::super::decode::within_bounds;
use super::super::test_pictures::{
    encoded, gif_announcing, jpeg, jpeg_announcing, png_announcing, sample, samples,
    webp_announcing,
};
use super::*;

const HUGE: u32 = 30_000;

/// F412: a picture of 30,000 × 30,000 pixels of a few kilobytes, in each of
/// the four formats, is refused on its header.
#[test]
fn a_huge_picture_of_a_few_kilobytes_is_refused_on_its_header() {
    let [png, jpeg, _, _] = samples();
    let huge = [
        ("png", png_announcing(&png.1, (HUGE, HUGE), 8, 6)),
        ("jpeg", jpeg_announcing(&jpeg.1, HUGE as u16, HUGE as u16)),
        ("webp", webp_announcing((HUGE, HUGE))),
        ("gif", gif_announcing((HUGE as u16, HUGE as u16))),
    ];
    let refused = PictureError::Dimensions {
        width: HUGE,
        height: HUGE,
    };
    for (format, bytes) in huge {
        assert!(bytes.len() < 16 * 1024, "{format}: {} bytes", bytes.len());
        assert_eq!(header(&bytes), Err(refused), "{format}");
        assert_eq!(card(&bytes).err(), Some(refused), "{format}");
    }
}

/// F412: 2,828 × 2,828 pixels (7,997,584) pass, 2,829 × 2,828 (8,000,412)
/// do not.
#[test]
fn a_jpeg_passes_up_to_eight_million_pixels() {
    let small = &samples()[1].1;
    assert_eq!(header(&jpeg_announcing(small, 2_828, 2_828)), Ok(()));
    let over = jpeg_announcing(small, 2_829, 2_828);
    let refused = PictureError::Dimensions {
        width: 2_829,
        height: 2_828,
    };
    assert_eq!(header(&over), Err(refused));
    assert!(header(&jpeg_announcing(small, 2_828, 2_829)).is_err());
}

/// F412: a real JPEG of 2,828 × 2,828 pixels is decoded and reduced.
#[test]
fn a_jpeg_at_the_cap_is_decoded() {
    let image = RgbImage::from_fn(2_828, 2_828, |x, y| {
        image::Rgb([(x / 12) as u8, (y / 12) as u8, 128])
    });
    let thumbnail = card(&jpeg(&image, 50)).unwrap();
    assert_eq!((thumbnail.width.get(), thumbnail.height.get()), (400, 400));
}

/// F412: 16 bits a channel count: a 16-bit RGBA PNG of 2,828 × 2,828 takes
/// more than 64 MiB with its 8-bit copy, and is refused on its header.
#[test]
fn a_sixteen_bit_png_at_the_pixel_cap_is_refused() {
    let png = &samples()[0].1;
    let deep = png_announcing(png, (2_828, 2_828), 16, 6);
    let bytes = 2_828 * 2_828 * 12;
    assert_eq!(header(&deep), Err(PictureError::Memory(bytes)));
    assert_eq!(card(&deep).err(), Some(PictureError::Memory(bytes)));
    assert_eq!(header(&png_announcing(png, (2_828, 2_828), 8, 6)), Ok(()));
}

#[test]
fn the_bounds_count_sides_pixels_and_depth() {
    let ok = |width, height, color| within_bounds(width, height, color).is_ok();
    assert!(ok(1, 1, ColorType::Rgba8));
    assert!(ok(8_192, 976, ColorType::Rgba8));
    assert!(ok(2_828, 2_828, ColorType::Rgba8));
    assert!(ok(2_828, 2_828, ColorType::Rgb8));
    assert!(ok(2_828, 2_828, ColorType::La16));
    assert!(!ok(8_193, 1, ColorType::L8));
    assert!(!ok(1, 8_193, ColorType::L8));
    assert!(!ok(0, 10, ColorType::Rgba8));
    assert!(!ok(10, 0, ColorType::Rgba8));
    assert!(!ok(4_000, 2_001, ColorType::L8));
    assert!(!ok(u32::MAX, u32::MAX, ColorType::L8));
    assert!(!ok(2_828, 2_828, ColorType::Rgba16));
    assert!(!ok(2_828, 2_828, ColorType::Rgb16));
    assert!(ok(2_000, 2_000, ColorType::Rgba16));
}

/// F412: a header announcing 100 × 100 pixels over the data of a larger
/// picture: the decoding is sized on the header, never on the data.
#[test]
fn a_header_announcing_less_than_its_data_is_decoded_at_its_word() {
    let image = sample(320, 240, false);
    let png = png_announcing(&encoded(&image, ImageFormat::Png), (100, 100), 8, 6);
    let jpeg = jpeg_announcing(&encoded(&image, ImageFormat::Jpeg), 100, 100);
    for (format, bytes) in [("png", png), ("jpeg", jpeg)] {
        assert_eq!(header(&bytes), Ok(()), "{format}");
        match direct(&bytes) {
            Ok((thumbnail, picture)) => {
                for encoded in [thumbnail, picture] {
                    let sides = (encoded.width.get(), encoded.height.get());
                    assert_eq!(sides, (100, 100), "{format}");
                }
            }
            Err(error) => assert_eq!(error, PictureError::Unreadable, "{format}"),
        }
    }
}
