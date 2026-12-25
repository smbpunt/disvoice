//! F234, F239: images too large to be prepared are refused before they
//! are decoded, and a rewritten image is not heavier than it needs to be.

use image::GenericImageView;
use image::codecs::gif::GifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};

use super::meta::{chunk, zlib_stored};
use super::*;
use crate::files::encode::Conversion;

/// 32 × 32 px of noise as a lossy WebP (`cwebp -q 20`), 238 bytes.
const LOSSY_WEBP: &str = "52494646e60000005745425056503820da000000d006009d012a200020003f3990bd582f29a623a80aa9e027096c009d32832ed18106025883797b0809098dda48371c2fafea53b5ce67fa62e65f5d0cd4eb7000fec8669c1daa684fda5e515a15836e1e81f49f1f7eca4f4e40babe7a5903e9ab24f2327cb624314cef414fd20a65669b431648c40dabe1f55e4b3af6ab194252efa40b3e2e109e61dcdb3c2e50cde66a081fa9ebc4d083f7bde7a6d29da471cfe6228bd8bbb6c41893fadec74bb60b76d623a10d383b6f64bbff1f6e18ac2637aee6f5382ea32b7f1beb9c87dc999b22359043e67d6e7d409000";

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap_or_else(|e| panic!("{e}")))
        .collect()
}

/// Valid PNG whose header announces `width` × `height` RGBA pixels, with
/// almost no data behind it.
fn png_announcing(width: u32, height: u32) -> Vec<u8> {
    let mut header = width.to_be_bytes().to_vec();
    header.extend(height.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &header));
    out.extend(chunk(b"IDAT", &zlib_stored(&[0; 16])));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// Pixels of every kind, which compress badly.
fn noise(width: u32, height: u32) -> RgbImage {
    let mut state = 0x2545_F491_u32;
    RgbImage::from_fn(width, height, |_, _| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let [r, g, b, _] = state.to_le_bytes();
        Rgb([r, g, b])
    })
}

#[test]
fn the_memory_cap_lets_8000_px_through_and_nothing_above_it() {
    assert!(fits_in_memory(MAX_DECODED_BYTES));
    assert!(!fits_in_memory(MAX_DECODED_BYTES + 1));
    assert!(
        fits_in_memory(8_000 * 8_000 * 4),
        "8,000 px with transparency"
    );
    assert!(!fits_in_memory(8_200 * 8_200 * 4));
}

#[test]
fn a_header_announcing_a_huge_image_is_refused_before_decoding() {
    // 50,000 × 50,000 RGBA: 10 GB if it were decoded.
    let bomb = png_announcing(50_000, 50_000);
    assert!(bomb.len() < 100);
    assert_eq!(prepare(&bomb, MAX), Err(ImageRefusal::TooManyPixels));
    // The same header with sizes that fit: read, then found truncated.
    assert_eq!(prepare(&png_announcing(4, 4), MAX), Ok(Prepared::Plain));
}

#[test]
fn a_gif_wider_than_the_protocol_allows_is_refused() {
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut out);
        let frame = Frame::new(RgbaImage::from_pixel(40_000, 1, Rgba([1, 2, 3, 255])));
        assert!(encoder.encode_frame(frame).is_ok());
    }
    assert_eq!(prepare(&out, MAX), Err(ImageRefusal::Dimensions));
}

#[test]
fn a_lossy_webp_made_heavier_becomes_a_lighter_jpeg() {
    let source = hex(LOSSY_WEBP);
    let original = decoded(&source);
    assert_eq!(original.dimensions(), (32, 32));
    let lossless = encode(&original, Still::Webp, (u64::MAX, MAX));
    let lossless = lossless.unwrap_or_else(|error| panic!("{error}")).bytes;
    assert!(
        lossless.len() > source.len(),
        "rewriting it lossless makes it heavier"
    );
    let Ok(Prepared::Rewritten {
        bytes,
        preview,
        conversion,
    }) = prepare(&source, MAX)
    else {
        panic!("not rewritten");
    };
    assert_eq!(conversion, Conversion::ToJpeg);
    assert_eq!(preview.format, ImageFormat::Jpeg);
    assert_eq!(sniff(&bytes), Some(ImageFormat::Jpeg));
    assert!(
        bytes.len() < lossless.len(),
        "{} ≥ {}",
        bytes.len(),
        lossless.len()
    );
    assert_eq!(decoded(&bytes).dimensions(), (32, 32));
}

#[test]
fn a_low_quality_jpeg_stays_a_jpeg_and_its_size_is_judged_after() {
    let mut source = Vec::new();
    let written =
        noise(256, 256).write_with_encoder(JpegEncoder::new_with_quality(&mut source, 10));
    assert!(written.is_ok());
    let (bytes, preview) = rewritten(ready(&source));
    assert_eq!(preview.format, ImageFormat::Jpeg);
    // Encoded again at quality 90: heavier than the original. The draft
    // judges the limit on these bytes (F234) and refuses them above it.
    assert!(
        bytes.len() > source.len(),
        "{} ≤ {}",
        bytes.len(),
        source.len()
    );
    let Ok(Prepared::Rewritten { bytes: tight, .. }) = prepare(&source, 1) else {
        panic!("not rewritten");
    };
    assert_eq!(tight.len(), bytes.len(), "no other format for a JPEG");
}

#[test]
fn a_translucent_image_is_never_turned_into_a_jpeg() {
    let opaque = noise(64, 64);
    let source = RgbaImage::from_fn(64, 64, |x, y| {
        let Rgb([r, g, b]) = *opaque.get_pixel(x, y);
        Rgba([r, g, b, if x == 0 { 128 } else { 255 }])
    });
    let source = png(&DynamicImage::ImageRgba8(source));
    // Limit of 1 byte: nothing fits, the format stays and the draft refuses.
    let Ok(Prepared::Rewritten {
        bytes, conversion, ..
    }) = prepare(&source, 1)
    else {
        panic!("not rewritten");
    };
    assert_eq!(conversion, Conversion::Kept);
    assert_eq!(sniff(&bytes), Some(ImageFormat::Png));
}

#[test]
fn an_opaque_png_above_the_limit_becomes_a_jpeg_if_lighter() {
    let source = png_of(&noise(128, 128), CompressionType::Default);
    let (kept, _) = rewritten(ready(&source));
    assert_eq!(
        sniff(&kept),
        Some(ImageFormat::Png),
        "under the limit: kept"
    );
    let Ok(Prepared::Rewritten {
        bytes, conversion, ..
    }) = prepare(&source, 1_000)
    else {
        panic!("not rewritten");
    };
    assert_eq!(conversion, Conversion::ToJpeg);
    assert!(bytes.len() < kept.len());
}

/// Lines of text of a screenshot: 16 glyphs of 8 × 8 px that repeat, in
/// 4 inks on a plain background.
fn screenshot() -> RgbImage {
    let glyphs = noise(16, 2);
    let line = noise(80, 60);
    RgbImage::from_fn(640, 480, |x, y| {
        let Rgb([glyph, ink, _]) = *line.get_pixel(x / 8, y / 8);
        let bits = glyphs
            .get_pixel(u32::from(glyph % 16), u32::from(y % 8 > 3))
            .0;
        let row = bits[usize::try_from(y % 3).unwrap_or(0)];
        if row >> (x % 8) & 1 == 0 {
            return Rgb([24, 26, 32]);
        }
        Rgb([
            [230, 230, 240],
            [120, 170, 250],
            [240, 190, 90],
            [140, 210, 130],
        ][usize::from(ink % 4)])
    })
}

fn png_of(image: &RgbImage, compression: CompressionType) -> Vec<u8> {
    let mut out = Vec::new();
    let encoder = PngEncoder::new_with_quality(&mut out, compression, FilterType::Adaptive);
    assert!(image.write_with_encoder(encoder).is_ok());
    out
}

/// Encoded again at the fastest compression, a screenshot outweighed its
/// original and left as a JPEG, with loss.
#[test]
fn a_screenshot_is_sent_as_a_png_without_loss() {
    let shot = screenshot();
    let source = png_of(&shot, CompressionType::Default);
    let fast = png_of(&shot, CompressionType::Fast);
    let lossy = encode(&decoded(&source), Still::Jpeg, (0, 0));
    let lossy = lossy.unwrap_or_else(|error| panic!("{error}")).bytes;
    assert!(
        fast.len() > source.len() && fast.len() > lossy.len(),
        "original {}, fast {}, JPEG {}",
        source.len(),
        fast.len(),
        lossy.len()
    );
    let (bytes, preview) = rewritten(ready(&source));
    assert_eq!(preview.format, ImageFormat::Png);
    assert!(bytes.len() <= source.len());
    assert_eq!(decoded(&bytes).to_rgb8(), shot, "every pixel kept");
}
