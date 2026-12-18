//! F297, F298: profile pictures built by the tests themselves, never
//! stored files.

use image::codecs::webp::WebPEncoder;
use image::{Rgb, RgbImage, Rgba, RgbaImage};

use super::*;
use crate::files::picture::tests::{
    BLUE, GREEN, RED, WHITE, decoded, exif_of, gif, jpeg, png as png_of, webp, with_exif,
};

/// Is a decoded colour close to the expected one (JPEG is lossy)?
pub(super) fn close(pixel: Rgb<u8>, expected: [u8; 3]) -> bool {
    pixel
        .0
        .iter()
        .zip(expected)
        .all(|(got, want)| got.abs_diff(want) < 40)
}

/// Square of `side` px in four plain quarters: red, green / blue, white.
pub(super) fn square(side: u32) -> RgbImage {
    let half = side / 2;
    RgbImage::from_fn(side, side, |x, y| match (x < half, y < half) {
        (true, true) => Rgb(RED),
        (false, true) => Rgb(GREEN),
        (true, false) => Rgb(BLUE),
        (false, false) => Rgb(WHITE),
    })
}

/// Colours of the four quarters: top left, top right, bottom left, bottom
/// right.
pub(super) fn quarters_of(bytes: &[u8]) -> [Rgb<u8>; 4] {
    let image = decoded(bytes).to_rgb8();
    let (side, quarter) = (image.width(), image.width() / 4);
    let far = side - quarter;
    [
        *image.get_pixel(quarter, quarter),
        *image.get_pixel(far, quarter),
        *image.get_pixel(quarter, far),
        *image.get_pixel(far, far),
    ]
}

pub(super) fn prepared(bytes: &[u8]) -> PreparedPhoto {
    prepare_photo(bytes).unwrap_or_else(|refusal| panic!("refused: {refusal}"))
}

pub(super) fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// F298: a JPEG with EXIF and a GPS position loses every metadata, and
/// each of the 8 orientations is applied.
#[test]
fn a_jpeg_loses_its_metadata_and_is_turned_upright() {
    let source = jpeg(&square(64));
    let expected: [(u16, [[u8; 3]; 4]); 8] = [
        (1, [RED, GREEN, BLUE, WHITE]),
        (2, [GREEN, RED, WHITE, BLUE]),
        (3, [WHITE, BLUE, GREEN, RED]),
        (4, [BLUE, WHITE, RED, GREEN]),
        (5, [RED, BLUE, GREEN, WHITE]),
        (6, [BLUE, RED, WHITE, GREEN]),
        (7, [WHITE, GREEN, BLUE, RED]),
        (8, [GREEN, WHITE, RED, BLUE]),
    ];
    for (orientation, colours) in expected {
        let photo = with_exif(&source, orientation);
        assert!(exif_of(&photo).is_some(), "the source carries its EXIF");
        assert!(contains(&photo, b"Exif"));
        let out = prepared(&photo);
        assert_eq!(out.format, AvatarFormat::Jpeg);
        assert_eq!(out.side.get(), 64);
        assert_eq!(exif_of(&out.bytes), None, "orientation {orientation}");
        assert!(!contains(&out.bytes, b"Exif"), "orientation {orientation}");
        // No APP1 segment (EXIF and its GPS position, XMP) at all: in the
        // image data, 0xFF is never followed by 0xE1.
        assert!(
            !contains(&out.bytes, &[0xFF, 0xE1]),
            "orientation {orientation}"
        );
        let found = quarters_of(&out.bytes);
        for (place, (got, want)) in found.iter().zip(colours).enumerate() {
            assert!(
                close(*got, want),
                "orientation {orientation}, quarter {place}: {got:?}"
            );
        }
    }
}

/// F298: landscape and portrait are cropped to the square of their
/// centre; a square stays whole.
#[test]
fn landscape_portrait_and_square_are_cropped_around_their_centre() {
    let thirds = |width: u32, height: u32| {
        RgbImage::from_fn(width, height, |x, y| {
            let place = if width > height {
                x * 3 / width
            } else {
                y * 3 / height
            };
            Rgb([RED, GREEN, BLUE][place as usize])
        })
    };
    for (width, height) in [(300, 100), (100, 300)] {
        let out = prepared(&jpeg(&thirds(width, height)));
        assert_eq!(out.side.get(), 100, "{width} × {height}");
        let image = decoded(&out.bytes).to_rgb8();
        assert_eq!(image.dimensions(), (100, 100));
        for (x, y) in [(4, 4), (95, 4), (4, 95), (95, 95), (50, 50)] {
            assert!(close(*image.get_pixel(x, y), GREEN), "{width} × {height}");
        }
    }
    let out = prepared(&jpeg(&square(120)));
    assert_eq!(out.side.get(), 120);
    let found = quarters_of(&out.bytes);
    for (got, want) in found.iter().zip([RED, GREEN, BLUE, WHITE]) {
        assert!(close(*got, want), "{got:?}");
    }
}

/// F298: 256 px stays, 257 px is reduced to 256, 100 px is not enlarged.
#[test]
fn only_a_picture_above_256_px_is_reduced() {
    for (side, expected) in [(256, 256), (257, 256), (100, 100), (1, 1)] {
        let out = prepared(&jpeg(&square(side)));
        assert_eq!(out.side.get(), expected, "{side} px");
        let back = decoded(&out.bytes);
        assert_eq!(u64::from(back.width()), expected, "{side} px");
        assert_eq!(u64::from(back.height()), expected, "{side} px");
    }
}

/// P2: a PNG with transparency stays a PNG, its transparency kept.
#[test]
fn a_png_keeps_its_transparency() {
    let image = RgbaImage::from_fn(80, 80, |x, _| {
        if x < 40 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 0])
        }
    });
    let out = prepared(&png_of(&DynamicImage::ImageRgba8(image)));
    assert_eq!(out.format, AvatarFormat::Png);
    let back = decoded(&out.bytes).to_rgba8();
    assert_eq!(back.get_pixel(10, 10).0, [255, 0, 0, 255]);
    assert_eq!(back.get_pixel(70, 70).0[3], 0);
    // An opaque PNG becomes a JPEG.
    let opaque = prepared(&png_of(&DynamicImage::ImageRgb8(square(80))));
    assert_eq!(opaque.format, AvatarFormat::Jpeg);
}

/// F297: a WebP is accepted, sent as a JPEG without its metadata.
#[test]
fn a_webp_is_accepted() {
    let out = prepared(&webp(&square(90)));
    assert_eq!(out.format, AvatarFormat::Jpeg);
    assert_eq!(out.side.get(), 90);
    assert!(close(quarters_of(&out.bytes)[0], RED));
}

/// RIFF chunk: kind, little-endian length, data, padding byte.
pub(super) fn riff_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = kind.to_vec();
    out.extend(u32::try_from(data.len()).unwrap_or(0).to_le_bytes());
    out.extend(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}

/// 24-bit little-endian value of a WebP header.
pub(super) fn three(value: u32) -> [u8; 3] {
    let [a, b, c, _] = value.to_le_bytes();
    [a, b, c]
}

/// Animated WebP of 32 × 32 px in two frames: red then blue.
fn animated_webp() -> Vec<u8> {
    let side = 32;
    let mut body = b"WEBP".to_vec();
    let mut vp8x = vec![0x02, 0, 0, 0];
    vp8x.extend(three(side - 1));
    vp8x.extend(three(side - 1));
    body.extend(riff_chunk(b"VP8X", &vp8x));
    body.extend(riff_chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]));
    for colour in [RED, BLUE] {
        let mut frame = Vec::new();
        let image = RgbImage::from_pixel(side, side, Rgb(colour));
        let written = image.write_with_encoder(WebPEncoder::new_lossless(&mut frame));
        assert!(written.is_ok());
        let mut anmf = Vec::new();
        anmf.extend(three(0));
        anmf.extend(three(0));
        anmf.extend(three(side - 1));
        anmf.extend(three(side - 1));
        anmf.extend(three(100));
        anmf.push(0);
        // The VP8L chunk of the still WebP, after its RIFF header.
        anmf.extend(&frame[12..]);
        body.extend(riff_chunk(b"ANMF", &anmf));
    }
    let mut out = b"RIFF".to_vec();
    out.extend(u32::try_from(body.len()).unwrap_or(0).to_le_bytes());
    out.extend(body);
    out
}

/// P7: an animated WebP is accepted; its first frame is kept.
#[test]
fn an_animated_webp_keeps_its_first_frame() {
    let out = prepared(&animated_webp());
    assert_eq!(out.side.get(), 32);
    let image = decoded(&out.bytes).to_rgb8();
    assert!(
        close(*image.get_pixel(16, 16), RED),
        "{:?}",
        image.get_pixel(16, 16)
    );
}

/// F297: a GIF, animated or not, is refused.
#[test]
fn a_gif_is_refused() {
    assert_eq!(prepare_photo(&gif()), Err(PhotoRefusal::Gif));
}

/// F297: a fake PNG, a truncated file, text or an empty file are not
/// images.
#[test]
fn fake_and_truncated_files_are_not_images() {
    let mut fake = b"\x89PNG\r\n\x1a\n".to_vec();
    fake.extend(b"rien d'une image");
    let whole = png_of(&DynamicImage::ImageRgb8(square(64)));
    let truncated = &whole[..whole.len() / 2];
    let cases: [&[u8]; 5] = [&fake, truncated, b"bonjour", b"", &[0xFF, 0xD8, 0xFF, 0xE0]];
    for bytes in cases {
        assert_eq!(
            prepare_photo(bytes),
            Err(PhotoRefusal::NotAnImage),
            "{bytes:?}"
        );
    }
}

/// A valid PNG made exactly `length` bytes long by data after its end.
fn png_of_length(length: usize) -> Vec<u8> {
    let mut bytes = png_of(&DynamicImage::ImageRgb8(square(64)));
    assert!(bytes.len() < length);
    bytes.resize(length, 0);
    bytes
}

/// F297: 2 MiB is accepted, 2 MiB + 1 byte refused, in memory and read
/// from a file.
#[test]
fn two_mib_is_the_limit() {
    let limit = usize::try_from(MAX_PHOTO_FILE_BYTES).unwrap_or(usize::MAX);
    assert_eq!(limit, 2 * 1024 * 1024);
    let dir = tempfile::tempdir().expect("temporary folder");
    let at = dir.path().join("limite.png");
    let above = dir.path().join("au-dessus.png");
    std::fs::write(&at, png_of_length(limit)).expect("written");
    std::fs::write(&above, png_of_length(limit + 1)).expect("written");
    assert!(prepare_photo(&png_of_length(limit)).is_ok());
    assert_eq!(
        prepare_photo(&png_of_length(limit + 1)),
        Err(PhotoRefusal::TooHeavy)
    );
    assert!(read_photo(&at).is_ok());
    assert_eq!(read_photo(&above), Err(PhotoRefusal::TooHeavy));
    assert_eq!(
        read_photo(&dir.path().join("absente.png")),
        Err(PhotoRefusal::NotAnImage)
    );
}

/// Noise that no encoder can make small: a pseudo-random byte per channel.
fn noise(seed: u32) -> impl FnMut() -> u8 {
    let mut state = seed;
    move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state.to_le_bytes()[0]
    }
}

/// F298: the result always fits in 256 KiB, even for noise, translucent
/// (PNG, side lowered) or opaque (JPEG).
#[test]
fn the_result_always_fits_in_256_kib() {
    let mut next = noise(7);
    let translucent = RgbaImage::from_fn(256, 256, |_, _| Rgba([next(), next(), next(), next()]));
    let out = prepared(&png_of(&DynamicImage::ImageRgba8(translucent)));
    assert_eq!(out.format, AvatarFormat::Png);
    assert!(out.bytes.len() as u64 <= MAX_AVATAR_BYTES);
    assert!(out.side.get() < 256, "a smaller side: {}", out.side.get());
    assert_eq!(u64::from(decoded(&out.bytes).width()), out.side.get());

    let mut next = noise(11);
    let opaque = RgbImage::from_fn(600, 600, |_, _| Rgb([next(), next(), next()]));
    let source = jpeg(&opaque);
    assert!(source.len() as u64 <= MAX_PHOTO_FILE_BYTES);
    let out = prepared(&source);
    assert_eq!(out.format, AvatarFormat::Jpeg);
    assert!(out.bytes.len() as u64 <= MAX_AVATAR_BYTES);
    assert_eq!(out.side.get(), 256);
}
