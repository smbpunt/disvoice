//! F298: what a prepared picture leaves behind (every metadata of JPEG,
//! PNG and WebP sources), its orientation on a large landscape, and a
//! header announcing huge dimensions refused before any pixel is
//! allocated. Sources built by the tests themselves.

use image::codecs::webp::WebPEncoder;
use image::{Rgb, RgbImage, Rgba, RgbaImage};

use super::tests::{close, contains, prepared, quarters_of, riff_chunk, square, three};
use super::*;
use crate::files::picture::tests::{BLUE, GREEN, RED, WHITE, jpeg, png as png_of, with_exif};

/// Text every metadata of the sources carries, to be looked for in what
/// comes out.
const SECRET: &[u8] = b"SECRET";

/// A JPEG segment: marker, big-endian length, payload.
fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let length = u16::try_from(payload.len() + 2).unwrap_or(u16::MAX);
    let mut out = vec![0xFF, marker];
    out.extend(length.to_be_bytes());
    out.extend(payload);
    out
}

/// Markers of the JPEG segments before the image data.
fn jpeg_markers(jpeg: &[u8]) -> Vec<u8> {
    let mut markers = Vec::new();
    let mut at = 2;
    while at + 4 <= jpeg.len() && jpeg[at] == 0xFF && jpeg[at + 1] != 0xDA {
        markers.push(jpeg[at + 1]);
        at += 2 + usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
    }
    markers
}

/// CRC-32 of a PNG chunk (ISO 3309), bit by bit.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// A PNG chunk: length, kind, data, CRC.
fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = u32::try_from(data.len())
        .unwrap_or(0)
        .to_be_bytes()
        .to_vec();
    let mut body = kind.to_vec();
    body.extend(data);
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
    out
}

/// `data` in a zlib stream of one stored block.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let length = u16::try_from(data.len()).unwrap_or(u16::MAX);
    let mut out = vec![0x78, 0x01, 0x01];
    out.extend(length.to_le_bytes());
    out.extend((!length).to_le_bytes());
    out.extend(data);
    let (mut a, mut b) = (1_u32, 0_u32);
    for byte in data {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    out.extend(((b << 16) | a).to_be_bytes());
    out
}

/// Kinds of the chunks of a PNG.
fn png_chunks(png: &[u8]) -> Vec<[u8; 4]> {
    let mut kinds = Vec::new();
    let mut at = 8;
    while at + 8 <= png.len() {
        let length = u32::from_be_bytes([png[at], png[at + 1], png[at + 2], png[at + 3]]);
        kinds.push([png[at + 4], png[at + 5], png[at + 6], png[at + 7]]);
        at += 12 + usize::try_from(length).unwrap_or(usize::MAX - at);
    }
    kinds
}

/// A small TIFF block, as EXIF carries it, with the secret in it.
fn tiff() -> Vec<u8> {
    let mut out = b"II*\0".to_vec();
    out.extend(8_u32.to_le_bytes());
    out.extend(0_u16.to_le_bytes());
    out.extend(0_u32.to_le_bytes());
    out.extend(b"SECRET-GPS");
    out
}

/// F298: ICC profile (APP2), comment (COM) and IPTC (APP13) of a JPEG are
/// left behind, like its EXIF.
#[test]
fn a_jpeg_loses_its_icc_comment_and_iptc() {
    let source = with_exif(&jpeg(&square(64)), 1);
    let mut icc = b"ICC_PROFILE\0\x01\x01".to_vec();
    icc.extend(b"SECRET-ICC");
    let mut photo = source[..2].to_vec();
    photo.extend(segment(0xE2, &icc));
    photo.extend(segment(0xFE, b"SECRET-COM"));
    photo.extend(segment(0xED, b"Photoshop 3.0\0SECRET-IPTC"));
    photo.extend(&source[2..]);
    let markers = jpeg_markers(&photo);
    assert!([0xE1, 0xE2, 0xFE, 0xED].iter().all(|m| markers.contains(m)));

    let out = prepared(&photo);
    assert_eq!(out.format, AvatarFormat::Jpeg);
    let markers = jpeg_markers(&out.bytes);
    for marker in [0xE1, 0xE2, 0xED, 0xFE] {
        assert!(!markers.contains(&marker), "{marker:#X} in {markers:X?}");
    }
    assert!(!contains(&out.bytes, SECRET));
    assert!(close(quarters_of(&out.bytes)[0], RED));
}

/// F298: `tEXt`, `iTXt`, `eXIf` and `iCCP` of a PNG are left behind; a
/// translucent one stays a PNG of pixels only.
#[test]
fn a_png_loses_its_text_exif_and_icc() {
    let image = RgbaImage::from_fn(48, 48, |x, _| {
        Rgba([200, 30, 30, if x < 24 { 0 } else { 255 }])
    });
    let source = png_of(&image.into());
    let mut icc = b"profil\0\0".to_vec();
    icc.extend(zlib_stored(b"SECRET-ICC"));
    let ihdr_end = 8 + 25;
    let mut photo = source[..ihdr_end].to_vec();
    photo.extend(png_chunk(b"iCCP", &icc));
    photo.extend(png_chunk(b"tEXt", b"Comment\0SECRET-TEXT"));
    photo.extend(png_chunk(b"iTXt", b"Author\0\0\0fr\0\0SECRET-ITXT"));
    photo.extend(png_chunk(b"eXIf", &tiff()));
    photo.extend(&source[ihdr_end..]);
    assert_eq!(png_chunks(&photo).len(), png_chunks(&source).len() + 4);

    let out = prepared(&photo);
    assert_eq!(out.format, AvatarFormat::Png);
    for kind in png_chunks(&out.bytes) {
        assert!(
            [*b"IHDR", *b"IDAT", *b"IEND"].contains(&kind),
            "{}",
            String::from_utf8_lossy(&kind)
        );
    }
    assert!(!contains(&out.bytes, SECRET));
}

/// F298: EXIF and XMP of a WebP are left behind.
#[test]
fn a_webp_loses_its_exif_and_xmp() {
    let side = 40;
    let mut still = Vec::new();
    let image = RgbImage::from_fn(side, side, |_, _| Rgb(GREEN));
    assert!(
        image
            .write_with_encoder(WebPEncoder::new_lossless(&mut still))
            .is_ok()
    );
    let mut body = b"WEBP".to_vec();
    // Flags: EXIF (0x08) and XMP (0x04).
    let mut vp8x = vec![0x0C, 0, 0, 0];
    vp8x.extend(three(side - 1));
    vp8x.extend(three(side - 1));
    body.extend(riff_chunk(b"VP8X", &vp8x));
    // The VP8L chunk of the still WebP, after its RIFF header.
    body.extend(&still[12..]);
    body.extend(riff_chunk(b"EXIF", &tiff()));
    body.extend(riff_chunk(b"XMP ", b"<x:xmpmeta>SECRET-XMP</x:xmpmeta>"));
    let mut photo = b"RIFF".to_vec();
    photo.extend(u32::try_from(body.len()).unwrap_or(0).to_le_bytes());
    photo.extend(body);
    assert!(contains(&photo, SECRET));

    let out = prepared(&photo);
    assert_eq!(out.format, AvatarFormat::Jpeg);
    assert_eq!(out.side.get(), u64::from(side));
    assert!(!contains(&out.bytes, SECRET));
    assert!(!jpeg_markers(&out.bytes).contains(&0xE1));
    assert!(close(quarters_of(&out.bytes)[0], GREEN));
}

/// Landscape of 600 × 400 px: the square in its middle in four quarters
/// (red, green / blue, white), black bands on both sides.
fn landscape() -> RgbImage {
    let middle = square(400);
    RgbImage::from_fn(600, 400, |x, y| match x.checked_sub(100) {
        Some(x) if x < 400 => *middle.get_pixel(x, y),
        Some(_) | None => Rgb([0, 0, 0]),
    })
}

/// F298: on a large landscape, the middle is cropped, reduced to 256 px,
/// then turned by each of the 8 orientations.
#[test]
fn a_large_landscape_is_cropped_reduced_then_turned() {
    let source = jpeg(&landscape());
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
        let out = prepared(&with_exif(&source, orientation));
        assert_eq!(out.side.get(), 256, "orientation {orientation}");
        let quarters = quarters_of(&out.bytes);
        for (got, want) in quarters.into_iter().zip(colours) {
            assert!(close(got, want), "orientation {orientation}: {quarters:?}");
        }
    }
}

/// A PNG whose header announces `side` × `side` px, with almost no data.
fn huge_png(side: u32) -> Vec<u8> {
    let mut ihdr = side.to_be_bytes().to_vec();
    ihdr.extend(side.to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(png_chunk(b"IHDR", &ihdr));
    out.extend(png_chunk(b"IDAT", &zlib_stored(&[0; 16])));
    out.extend(png_chunk(b"IEND", &[]));
    out
}

/// A WebP whose canvas announces `side` × `side` px, around an image of
/// 1 px.
fn huge_webp(side: u32) -> Vec<u8> {
    let mut still = Vec::new();
    let image = RgbImage::from_pixel(1, 1, Rgb(RED));
    assert!(
        image
            .write_with_encoder(WebPEncoder::new_lossless(&mut still))
            .is_ok()
    );
    let mut body = b"WEBP".to_vec();
    let mut vp8x = vec![0, 0, 0, 0];
    vp8x.extend(three(side - 1));
    vp8x.extend(three(side - 1));
    body.extend(riff_chunk(b"VP8X", &vp8x));
    body.extend(&still[12..]);
    let mut out = b"RIFF".to_vec();
    out.extend(u32::try_from(body.len()).unwrap_or(0).to_le_bytes());
    out.extend(body);
    out
}

/// F297: a header announcing 50,000 × 50,000 px is refused on the header,
/// before the pixels are allocated, for PNG and WebP.
#[test]
fn a_huge_header_is_refused_before_decoding() {
    assert_eq!(
        prepare_photo(&huge_png(50_000)),
        Err(PhotoRefusal::TooManyPixels)
    );
    assert_eq!(
        prepare_photo(&huge_webp(50_000)),
        Err(PhotoRefusal::TooManyPixels)
    );
}
