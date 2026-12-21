//! F386, F388, F413: what comes out is re-encoded pixels only: no
//! metadata, no tail, never the original bytes; JPEG for an opaque
//! picture, PNG with transparency; turned as its EXIF says; the first frame
//! of an animated picture; within the sizes of F388.

use image::{ImageFormat, RgbImage, RgbaImage};
use sha2::{Digest, Sha256};

use super::super::PictureFormat;
use super::super::test_pictures::{
    COMMENT, animated_webp, apng, encoded as encode, exif_jpeg, gif, hand_png, holds, jpeg,
    png_chunk, png_with, sample, samples, solid,
};
use super::*;

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// F413: a JPEG with an EXIF block, a GPS position, a comment and an
/// embedded thumbnail comes out without any of them, turned upright.
#[test]
fn a_jpeg_loses_its_exif_position_comment_and_thumbnail() {
    let source = exif_jpeg();
    let (thumbnail, picture) = direct(&source).unwrap();
    for out in [&thumbnail, &picture] {
        for metadata in [
            &b"Exif"[..],
            b"MM\0\x2a",
            b"JFXX",
            COMMENT,
            b"SECRET",
            b"48.8584",
        ] {
            assert!(!holds(&out.bytes, metadata), "{metadata:?} left");
        }
        assert_eq!(out.format, PictureFormat::Jpeg);
        // Orientation 6: the 64 × 32 picture, turned a quarter clockwise.
        assert_eq!((out.width.get(), out.height.get()), (32, 64));
        let upright = pixels(out);
        let [r, _, b, _] = upright.get_pixel(16, 8).0;
        assert!(r > 200 && b < 60, "red on top: {r} {b}");
        let [r, _, b, _] = upright.get_pixel(16, 56).0;
        assert!(r < 60 && b > 200, "blue below: {r} {b}");
    }
}

/// F413: a PNG with `tEXt`, `iTXt`, `eXIf` and `iCCP` blocks comes out
/// without them.
#[test]
fn a_png_loses_its_text_exif_and_profile_blocks() {
    let png = encode(&sample(40, 30, true), ImageFormat::Png);
    let mut profile = b"sRGB-SECRET\0\0".to_vec();
    profile.extend_from_slice(&[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
    let chunks = [
        png_chunk(b"tEXt", b"Comment\0SECRET-PNG-TEXT"),
        png_chunk(b"iTXt", b"Author\0\0\0\0\0SECRET-AUTHOR"),
        png_chunk(b"eXIf", b"MM\0\x2a\0\0\0\x08\0\0"),
        png_chunk(b"iCCP", &profile),
    ];
    let source = png_with(&png, &chunks);
    let (thumbnail, picture) = direct(&source).unwrap();
    for out in [thumbnail, picture] {
        for metadata in [&b"tEXt"[..], b"iTXt", b"eXIf", b"iCCP", b"SECRET"] {
            assert!(!holds(&out.bytes, metadata), "{metadata:?} left");
        }
        assert_eq!(out.format, PictureFormat::Png, "transparent: a PNG");
    }
}

/// F413: a valid picture followed by a script or an archive (a
/// "polyglot") comes out without its tail.
#[test]
fn a_polyglot_loses_its_tail() {
    let tail = b"<script>alert(1)</script>PK\x03\x04archive\xff\xd9";
    for (format, sample) in samples() {
        let mut polyglot = sample.clone();
        polyglot.extend_from_slice(tail);
        let (thumbnail, picture) = direct(&polyglot).unwrap_or_else(|error| {
            panic!("{format}: {error}");
        });
        for out in [thumbnail, picture] {
            assert!(!holds(&out.bytes, b"<script>"), "{format}");
            assert!(!holds(&out.bytes, b"PK\x03\x04"), "{format}");
        }
    }
}

fn fingerprint(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

/// F413, choice P5: the fingerprint of what is served differs from that of
/// what was received, even for a small picture, made by other encoders
/// than the server's: a PNG written by hand, a JPEG with an EXIF block, a
/// WebP and a GIF.
#[test]
fn what_is_served_is_never_what_was_received() {
    let small = sample(24, 16, false);
    let sources = [
        ("png", hand_png(&small)),
        ("png with transparency", hand_png(&sample(24, 16, true))),
        ("jpeg", exif_jpeg()),
        ("webp", encode(&small, ImageFormat::WebP)),
        ("gif", gif(std::slice::from_ref(&small))),
    ];
    for (format, source) in sources {
        let (thumbnail, picture) = direct(&source).unwrap();
        for out in [thumbnail, picture] {
            assert_ne!(fingerprint(&out.bytes), fingerprint(&source), "{format}");
            assert!(!holds(&source, &out.bytes), "{format}");
        }
    }
}

/// F413: an opaque picture gives a JPEG, a transparent one a PNG,
/// whatever it came as.
#[test]
fn opaque_gives_a_jpeg_and_transparent_a_png() {
    let opaque = sample(30, 20, false);
    let clear = sample(30, 20, true);
    for format in [ImageFormat::Png, ImageFormat::WebP] {
        assert_eq!(
            card(&encode(&opaque, format)).unwrap().format,
            PictureFormat::Jpeg
        );
        assert_eq!(
            card(&encode(&clear, format)).unwrap().format,
            PictureFormat::Png
        );
    }
    assert_eq!(card(&gif(&[opaque])).unwrap().format, PictureFormat::Jpeg);
    let rgb = RgbImage::from_pixel(30, 20, image::Rgb([9, 9, 9]));
    assert_eq!(card(&jpeg(&rgb, 90)).unwrap().format, PictureFormat::Jpeg);
}

fn is_red(image: &RgbaImage) -> bool {
    let [r, g, b, _] = image.get_pixel(image.width() / 2, image.height() / 2).0;
    r > 200 && g < 60 && b < 60
}

/// F386: an animated GIF, WebP or PNG gives its first frame.
#[test]
fn an_animated_picture_gives_its_first_frame() {
    let frames = [solid(20, 20, RED), solid(20, 20, BLUE)];
    let animated = [
        ("gif", gif(&frames)),
        ("webp", animated_webp(&frames)),
        ("apng", apng(&frames)),
    ];
    for (format, bytes) in animated {
        let thumbnail = card(&bytes).unwrap_or_else(|error| panic!("{format}: {error}"));
        assert!(is_red(&pixels(&thumbnail)), "{format}: the first frame");
    }
}

/// F388: a large picture is reduced: a thumbnail within 400 × 400, a
/// displayed picture within 1,600 × 1,600, both within their size.
#[test]
fn a_large_picture_is_reduced_to_its_sizes() {
    let wide = encode(&sample(2_000, 500, false), ImageFormat::Png);
    let (thumbnail, picture) = direct(&wide).unwrap();
    assert_eq!((thumbnail.width.get(), thumbnail.height.get()), (400, 100));
    assert_eq!((picture.width.get(), picture.height.get()), (1_600, 400));
    let output = Output::DirectLink { thumbnail, picture };
    assert!(within_f388(&output));
    let small = card(&encode(&sample(30, 20, false), ImageFormat::Png)).unwrap();
    assert_eq!(
        (small.width.get(), small.height.get()),
        (30, 20),
        "never enlarged"
    );
}

/// F388: a picture too heavy at its sides is reduced until it fits: noise
/// with transparency, a PNG, cannot fit in 256 KiB at 400 × 400.
#[test]
fn a_picture_too_heavy_is_reduced_until_it_fits() {
    let mut state = 0x2545_F491_u32;
    let noise = RgbaImage::from_fn(400, 400, |_, _| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let [r, g, b, a] = state.to_le_bytes();
        image::Rgba([r, g, b, a | 0x80])
    });
    let thumbnail = card(&encode(&noise, ImageFormat::Png)).unwrap();
    assert_eq!(thumbnail.format, PictureFormat::Png);
    assert!(thumbnail.width.get() < 400);
    assert!(within_f388(&Output::Card(thumbnail)));
}
