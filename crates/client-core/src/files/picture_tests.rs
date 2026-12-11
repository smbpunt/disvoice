//! F239: images built by the tests themselves, never stored files.

use std::io::Cursor;

use image::codecs::gif::GifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, Frame, ImageDecoder, ImageReader, Rgb, RgbImage, Rgba, RgbaImage};

use super::*;

pub(crate) const RED: [u8; 3] = [255, 0, 0];
pub(crate) const GREEN: [u8; 3] = [0, 255, 0];
pub(crate) const BLUE: [u8; 3] = [0, 0, 255];
pub(crate) const WHITE: [u8; 3] = [255, 255, 255];

/// 64 × 32 image in four plain quarters: red, green / blue, white.
pub(crate) fn quarters() -> RgbImage {
    RgbImage::from_fn(64, 32, |x, y| match (x < 32, y < 16) {
        (true, true) => Rgb(RED),
        (false, true) => Rgb(GREEN),
        (true, false) => Rgb(BLUE),
        (false, false) => Rgb(WHITE),
    })
}

pub(crate) fn jpeg(image: &RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    let written = image.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 95));
    assert!(written.is_ok());
    out
}

pub(crate) fn png(image: &DynamicImage) -> Vec<u8> {
    let mut out = Vec::new();
    assert!(image.write_with_encoder(PngEncoder::new(&mut out)).is_ok());
    out
}

pub(crate) fn webp(image: &RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    let written = image.write_with_encoder(WebPEncoder::new_lossless(&mut out));
    assert!(written.is_ok());
    out
}

/// GIF of 600 × 300 in two frames: red then blue.
pub(crate) fn gif() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut out);
        for color in [RED, BLUE] {
            let [r, g, b] = color;
            let frame = Frame::new(RgbaImage::from_pixel(600, 300, Rgba([r, g, b, 255])));
            assert!(encoder.encode_frame(frame).is_ok());
        }
    }
    out
}

/// EXIF block with an orientation and a GPS position (48° 51' 30" N).
pub(crate) fn exif(orientation: u16) -> Vec<u8> {
    let mut tiff = b"II\x2a\x00\x08\x00\x00\x00".to_vec();
    let entry = |tiff: &mut Vec<u8>, tag: u16, kind: u16, count: u32, value: [u8; 4]| {
        tiff.extend(tag.to_le_bytes());
        tiff.extend(kind.to_le_bytes());
        tiff.extend(count.to_le_bytes());
        tiff.extend(value);
    };
    // IFD0 at 8: two entries, then the GPS IFD at 38.
    tiff.extend(2_u16.to_le_bytes());
    let [low, high] = orientation.to_le_bytes();
    entry(&mut tiff, 0x0112, 3, 1, [low, high, 0, 0]);
    entry(&mut tiff, 0x8825, 4, 1, 38_u32.to_le_bytes());
    tiff.extend(0_u32.to_le_bytes());
    // GPS IFD at 38: latitude reference and latitude (rationals at 68).
    tiff.extend(2_u16.to_le_bytes());
    entry(&mut tiff, 0x0001, 2, 2, *b"N\0\0\0");
    entry(&mut tiff, 0x0002, 5, 3, 68_u32.to_le_bytes());
    tiff.extend(0_u32.to_le_bytes());
    for value in [48_u32, 51, 30] {
        tiff.extend(value.to_le_bytes());
        tiff.extend(1_u32.to_le_bytes());
    }
    let mut block = b"Exif\0\0".to_vec();
    block.extend(tiff);
    block
}

/// The JPEG with an APP1 EXIF segment right after its start.
pub(crate) fn with_exif(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    let payload = exif(orientation);
    let length = u16::try_from(payload.len() + 2).unwrap_or(u16::MAX);
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(length.to_be_bytes());
    out.extend(payload);
    out.extend(&jpeg[2..]);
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

pub(crate) fn exif_of(bytes: &[u8]) -> Option<Vec<u8>> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    decoder.exif_metadata().ok().flatten()
}

/// Limit of the server, in bytes, by default.
pub(crate) const MAX: u64 = 10 * 1024 * 1024;

/// The file prepared under the default limit, never refused.
pub(crate) fn ready(bytes: &[u8]) -> Prepared {
    prepare(bytes, MAX).unwrap_or_else(|refusal| panic!("refused: {refusal}"))
}

pub(crate) fn rewritten(prepared: Prepared) -> (Vec<u8>, Preview) {
    match prepared {
        Prepared::Rewritten { bytes, preview, .. } => (bytes, preview),
        other @ (Prepared::Plain | Prepared::Gif(_)) => panic!("not rewritten: {other:?}"),
    }
}

pub(crate) fn decoded(bytes: &[u8]) -> DynamicImage {
    image::load_from_memory(bytes).unwrap_or_else(|error| panic!("unreadable: {error}"))
}

pub(crate) fn sides(preview: &Preview) -> (u64, u64) {
    (preview.width.get(), preview.height.get())
}

pub(crate) fn close(actual: Rgb<u8>, expected: [u8; 3]) -> bool {
    actual
        .0
        .iter()
        .zip(expected)
        .all(|(a, e)| a.abs_diff(e) < 48)
}

#[test]
fn images_are_recognised_by_their_first_bytes() {
    assert_eq!(
        sniff(&png(&DynamicImage::new_rgb8(1, 1))),
        Some(ImageFormat::Png)
    );
    assert_eq!(sniff(&jpeg(&quarters())), Some(ImageFormat::Jpeg));
    assert_eq!(sniff(&webp(&quarters())), Some(ImageFormat::Webp));
    assert_eq!(sniff(&gif()), Some(ImageFormat::Gif));
    assert_eq!(sniff(b"%PDF-1.7"), None);
    assert_eq!(sniff(b"RIFF\0\0\0\0WAVE"), None);
    assert_eq!(sniff(b""), None);
}

#[test]
fn a_jpeg_loses_its_exif_and_gps_metadata() {
    let source = with_exif(&jpeg(&quarters()), 1);
    assert!(exif_of(&source).is_some(), "the test image carries EXIF");
    let (bytes, preview) = rewritten(ready(&source));
    assert_eq!(preview.format, ImageFormat::Jpeg);
    assert_eq!(exif_of(&bytes), None);
    let markers = jpeg_markers(&bytes);
    // Only the JFIF header among the application segments, no comment.
    assert!(
        markers
            .iter()
            .all(|marker| !(0xE1..=0xEF).contains(marker) && *marker != 0xFE),
        "{markers:x?}"
    );
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("Exif") && !text.contains("GPS"));
}

#[test]
fn the_eight_orientations_are_applied() {
    // Expected colours at the centre of the top-left and top-right
    // quarters once upright, for each EXIF value.
    let expected = [
        (1, RED, GREEN),
        (2, GREEN, RED),
        (3, WHITE, BLUE),
        (4, BLUE, WHITE),
        (5, RED, BLUE),
        (6, BLUE, RED),
        (7, WHITE, GREEN),
        (8, GREEN, WHITE),
    ];
    for (orientation, top_left, top_right) in expected {
        let source = with_exif(&jpeg(&quarters()), orientation);
        let (bytes, preview) = rewritten(ready(&source));
        let image = decoded(&bytes).to_rgb8();
        let turned = orientation >= 5;
        let size = if turned { (32, 64) } else { (64, 32) };
        assert_eq!(image.dimensions(), size, "orientation {orientation}");
        assert_eq!(sides(&preview), (u64::from(size.0), u64::from(size.1)));
        let (width, height) = image.dimensions();
        let left = *image.get_pixel(width / 4, height / 4);
        let right = *image.get_pixel(3 * width / 4, height / 4);
        assert!(close(left, top_left), "orientation {orientation}: {left:?}");
        assert!(
            close(right, top_right),
            "orientation {orientation}: {right:?}"
        );
        assert_eq!(exif_of(&bytes), None, "orientation {orientation}");
    }
}

#[test]
fn an_image_of_2560_px_is_kept_and_one_of_2561_is_reduced() {
    let image = |width| DynamicImage::ImageRgb8(RgbImage::from_pixel(width, 3, Rgb(BLUE)));
    let (bytes, preview) = rewritten(ready(&png(&image(2560))));
    assert_eq!(sides(&preview), (2560, 3));
    assert_eq!(decoded(&bytes).width(), 2560);
    let (bytes, preview) = rewritten(ready(&png(&image(2561))));
    assert_eq!(sides(&preview), (2560, 3));
    assert_eq!(decoded(&bytes).width(), 2560);
    let tall = DynamicImage::ImageRgb8(RgbImage::from_pixel(2, 5122, Rgb(BLUE)));
    let (_, preview) = rewritten(ready(&png(&tall)));
    assert_eq!(sides(&preview), (1, 2560), "proportions kept");
}

#[test]
fn a_png_keeps_its_transparency() {
    let source = RgbaImage::from_fn(500, 100, |x, _| Rgba([0, 128, 255, (x % 256) as u8]));
    let (bytes, preview) = rewritten(ready(&png(&DynamicImage::ImageRgba8(source))));
    assert_eq!(preview.format, ImageFormat::Png);
    assert_eq!(sides(&preview), (500, 100));
    let image = decoded(&bytes).to_rgba8();
    assert_eq!(image.get_pixel(10, 50).0, [0, 128, 255, 10]);
    let thumbnail = decoded(preview.thumbnail.bytes());
    assert!(preview.thumbnail.bytes().starts_with(b"\x89PNG"));
    assert_eq!((thumbnail.width(), thumbnail.height()), (400, 80));
    assert!(thumbnail.color().has_alpha());
}

#[test]
fn a_webp_is_rewritten_as_a_webp() {
    let source = RgbImage::from_pixel(600, 300, Rgb(GREEN));
    let (bytes, preview) = rewritten(ready(&webp(&source)));
    assert_eq!(preview.format, ImageFormat::Webp);
    assert_eq!(sniff(&bytes), Some(ImageFormat::Webp));
    assert_eq!(sides(&preview), (600, 300));
    let text = String::from_utf8_lossy(&bytes);
    assert!(!text.contains("EXIF") && !text.contains("XMP "));
    let thumbnail = decoded(preview.thumbnail.bytes());
    assert_eq!((thumbnail.width(), thumbnail.height()), (400, 200));
    assert!(matches!(
        preview.content(),
        UploadContent::Image {
            format: ImageFormat::Webp,
            ..
        }
    ));
}

#[test]
fn a_gif_gets_the_thumbnail_of_its_first_frame() {
    let Prepared::Gif(preview) = ready(&gif()) else {
        panic!("not a GIF");
    };
    assert_eq!(preview.format, ImageFormat::Gif);
    assert_eq!(sides(&preview), (600, 300));
    let thumbnail = decoded(preview.thumbnail.bytes()).to_rgb8();
    assert_eq!(thumbnail.dimensions(), (400, 200));
    assert!(close(*thumbnail.get_pixel(200, 100), RED), "first frame");
}

#[test]
fn an_unreadable_image_is_a_plain_file() {
    let whole = jpeg(&quarters());
    assert_eq!(ready(&whole[..100]), Prepared::Plain, "truncated JPEG");
    let whole = png(&DynamicImage::ImageRgb8(quarters()));
    assert_eq!(
        ready(&whole[..whole.len() / 2]),
        Prepared::Plain,
        "truncated PNG"
    );
    assert_eq!(
        ready(b"\x89PNG\r\n\x1a\nnot a png"),
        Prepared::Plain,
        "fake PNG"
    );
    assert_eq!(ready(&gif()[..20]), Prepared::Plain, "truncated GIF");
    assert_eq!(ready(b"just text"), Prepared::Plain);
}

#[path = "picture_meta_tests.rs"]
mod meta;
#[path = "picture_size_tests.rs"]
mod size;
