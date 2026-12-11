//! F239: what a rewritten image no longer carries, and an image turned
//! and reduced at once. The metadata are written into the sources by hand,
//! and the tests check that the sources do carry them.

use image::GenericImageView;

use super::*;

/// CRC-32 of PNG chunks (polynomial 0xEDB88320).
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

/// PNG chunk: length, kind, data, CRC.
pub(crate) fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
    let mut out = length.to_be_bytes().to_vec();
    let mut checked = kind.to_vec();
    checked.extend(data);
    out.extend(&checked);
    out.extend(crc32(&checked).to_be_bytes());
    out
}

/// Zlib stream of `data` in a single stored (uncompressed) block.
pub(crate) fn zlib_stored(data: &[u8]) -> Vec<u8> {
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

/// The PNG with these chunks inserted right after its header (IHDR).
fn png_with(png: &[u8], chunks: &[Vec<u8>]) -> Vec<u8> {
    // Signature (8) and IHDR chunk (4 + 4 + 13 + 4).
    let after_header = 33;
    let mut out = png[..after_header].to_vec();
    for chunk in chunks {
        out.extend(chunk);
    }
    out.extend(&png[after_header..]);
    out
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn a_png_loses_its_text_exif_and_colour_profile() {
    let mut icc = b"Profile\0\0".to_vec();
    icc.extend(zlib_stored(b"MARKER-ICC fake colour profile"));
    let source = png_with(
        &png(&DynamicImage::ImageRgb8(quarters())),
        &[
            chunk(b"iCCP", &icc),
            chunk(b"tEXt", b"Comment\0MARKER-TEXT"),
            chunk(b"eXIf", &exif(1)[6..]),
        ],
    );
    for marker in [b"iCCP".as_slice(), b"tEXt", b"eXIf", b"MARKER-TEXT"] {
        assert!(contains(&source, marker), "the source carries {marker:?}");
    }
    assert!(exif_of(&source).is_some(), "the source's EXIF is readable");
    let (bytes, preview) = rewritten(ready(&source));
    assert_eq!(preview.format, ImageFormat::Png);
    for marker in [
        b"iCCP".as_slice(),
        b"tEXt",
        b"zTXt",
        b"iTXt",
        b"eXIf",
        b"MARKER",
    ] {
        assert!(!contains(&bytes, marker), "{marker:?} left");
    }
    assert_eq!(decoded(&bytes).dimensions(), (64, 32));
}

/// Lossless WebP turned into an extended one (VP8X) with EXIF and XMP.
fn webp_with_metadata(image: &RgbImage) -> Vec<u8> {
    let simple = webp(image);
    // RIFF header (12), then the VP8L chunk as it is.
    let bitstream = &simple[12..];
    let (width, height) = image.dimensions();
    let mut vp8x = vec![0x08 | 0x04, 0, 0, 0];
    vp8x.extend(&(width - 1).to_le_bytes()[..3]);
    vp8x.extend(&(height - 1).to_le_bytes()[..3]);
    let riff_chunk = |kind: &[u8; 4], data: &[u8]| {
        let mut out = kind.to_vec();
        out.extend(u32::try_from(data.len()).unwrap_or(0).to_le_bytes());
        out.extend(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    };
    let mut body = b"WEBP".to_vec();
    body.extend(riff_chunk(b"VP8X", &vp8x));
    body.extend(bitstream);
    body.extend(riff_chunk(b"EXIF", &exif(1)[6..]));
    body.extend(riff_chunk(b"XMP ", b"<x:xmpmeta>MARKER-XMP</x:xmpmeta>"));
    let mut out = b"RIFF".to_vec();
    out.extend(u32::try_from(body.len()).unwrap_or(0).to_le_bytes());
    out.extend(body);
    out
}

#[test]
fn a_webp_loses_its_exif_and_xmp() {
    let source = webp_with_metadata(&quarters());
    for marker in [b"VP8X".as_slice(), b"EXIF", b"XMP ", b"MARKER-XMP"] {
        assert!(contains(&source, marker), "the source carries {marker:?}");
    }
    assert!(exif_of(&source).is_some(), "the source's EXIF is readable");
    assert_eq!(decoded(&source).dimensions(), (64, 32), "a valid source");
    let (bytes, preview) = rewritten(ready(&source));
    for marker in [b"EXIF".as_slice(), b"XMP ", b"MARKER", b"GPS"] {
        assert!(!contains(&bytes, marker), "{marker:?} left");
    }
    assert_eq!(exif_of(&bytes), None);
    assert_eq!(sides(&preview), (64, 32));
}

#[test]
fn a_large_photo_on_its_side_is_turned_and_reduced() {
    // 5,200 × 40 px, red on the left half, blue on the right; orientation
    // 6: turned a quarter clockwise, the left half goes on top.
    let source = RgbImage::from_fn(
        5_200,
        40,
        |x, _| {
            if x < 2_600 { Rgb(RED) } else { Rgb(BLUE) }
        },
    );
    let photo = with_exif(&jpeg(&source), 6);
    let (bytes, preview) = rewritten(ready(&photo));
    assert_eq!(sides(&preview), (20, 2_560));
    let image = decoded(&bytes).to_rgb8();
    assert_eq!(image.dimensions(), (20, 2_560));
    assert!(close(*image.get_pixel(10, 300), RED), "top");
    assert!(close(*image.get_pixel(10, 2_260), BLUE), "bottom");
    let thumbnail = decoded(preview.thumbnail.bytes()).to_rgb8();
    assert_eq!(thumbnail.dimensions(), (3, 400));
    assert!(close(*thumbnail.get_pixel(1, 50), RED), "thumbnail top");
    assert!(
        close(*thumbnail.get_pixel(1, 350), BLUE),
        "thumbnail bottom"
    );
    assert_eq!(exif_of(&bytes), None);
}
