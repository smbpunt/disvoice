//! Pictures built for the tests, small, in code: samples in the four
//! formats, headers rewritten to announce other sides, metadata, animated
//! pictures, and pictures made by other encoders than the server's.

use std::io::{Cursor, Write};

use flate2::Compression;
use flate2::write::ZlibEncoder;
use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};

/// A gradient of these sides; its left columns half transparent when
/// `translucent`.
pub(super) fn sample(width: u32, height: u32, translucent: bool) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        let alpha = if translucent && x < width / 4 {
            100
        } else {
            255
        };
        image::Rgba([(x * 5) as u8, (y * 3) as u8, (x ^ y) as u8, alpha])
    })
}

/// An image of one colour.
pub(super) fn solid(width: u32, height: u32, rgba: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(width, height, image::Rgba(rgba))
}

/// `image` encoded by `image` in `format`.
pub(super) fn encoded(image: &RgbaImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => {
            DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(image.clone()).to_rgb8())
                .write_to(&mut out, format)
                .unwrap()
        }
        _ => image.write_to(&mut out, format).unwrap(),
    }
    out.into_inner()
}

/// An opaque JPEG of `image`, at this quality.
pub(super) fn jpeg(image: &RgbImage, quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    image.write_with_encoder(encoder).unwrap();
    out
}

/// A GIF by the `gif` crate, one frame per image, each of the screen's
/// sides.
pub(super) fn gif(frames: &[RgbaImage]) -> Vec<u8> {
    let (width, height) = frames[0].dimensions();
    let (width, height) = (width as u16, height as u16);
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, width, height, &[]).unwrap();
        for image in frames {
            let mut rgba = image.as_raw().clone();
            let frame = gif::Frame::from_rgba_speed(width, height, &mut rgba, 10);
            encoder.write_frame(&frame).unwrap();
        }
    }
    out
}

/// The four samples, by format: PNG, JPEG, WebP and GIF of 48 × 32.
pub(super) fn samples() -> [(&'static str, Vec<u8>); 4] {
    let image = sample(48, 32, true);
    [
        ("png", encoded(&image, ImageFormat::Png)),
        ("jpeg", encoded(&image, ImageFormat::Jpeg)),
        ("webp", encoded(&image, ImageFormat::WebP)),
        ("gif", gif(&[image])),
    ]
}

/// A PNG chunk, its CRC included.
pub(super) fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    chunk.extend_from_slice(&crc.sum().to_be_bytes());
    chunk
}

/// Place of the first byte after the header chunk of a PNG.
const AFTER_IHDR: usize = 33;

/// The PNG with its header announcing other sides, depth and colour type,
/// the rest left as it is.
pub(super) fn png_announcing(png: &[u8], sides: (u32, u32), depth: u8, color: u8) -> Vec<u8> {
    let mut header = png[16..29].to_vec();
    header[0..4].copy_from_slice(&sides.0.to_be_bytes());
    header[4..8].copy_from_slice(&sides.1.to_be_bytes());
    header[8] = depth;
    header[9] = color;
    let mut out = png[..8].to_vec();
    out.extend(png_chunk(b"IHDR", &header));
    out.extend_from_slice(&png[AFTER_IHDR..]);
    out
}

/// The PNG with these chunks inserted after its header.
pub(super) fn png_with(png: &[u8], chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut out = png[..AFTER_IHDR].to_vec();
    for chunk in chunks {
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&png[AFTER_IHDR..]);
    out
}

/// The JPEG with its frame header announcing other sides.
pub(super) fn jpeg_announcing(jpeg: &[u8], width: u16, height: u16) -> Vec<u8> {
    let mut out = jpeg.to_vec();
    let mut at = 2;
    while at + 9 < out.len() {
        if out[at] == 0xFF && matches!(out[at + 1], 0xC0..=0xC2) {
            out[at + 5..at + 7].copy_from_slice(&height.to_be_bytes());
            out[at + 7..at + 9].copy_from_slice(&width.to_be_bytes());
            return out;
        }
        at += 2 + usize::from(u16::from_be_bytes([out[at + 2], out[at + 3]]));
    }
    panic!("no frame header");
}

/// The JPEG with these segments (marker, payload) inserted after its start
/// marker.
pub(super) fn jpeg_with(jpeg: &[u8], segments: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    for (marker, payload) in segments {
        out.extend_from_slice(&[0xFF, *marker]);
        out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(payload);
    }
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// A GIF whose screen and first frame announce `sides`, with almost no
/// pixel data.
pub(super) fn gif_announcing(sides: (u16, u16)) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend_from_slice(&sides.0.to_le_bytes());
    out.extend_from_slice(&sides.1.to_le_bytes());
    out.extend_from_slice(&[0x80, 0, 0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0x2C, 0, 0, 0, 0]);
    out.extend_from_slice(&sides.0.to_le_bytes());
    out.extend_from_slice(&sides.1.to_le_bytes());
    out.extend_from_slice(&[0, 2, 2, 0x4C, 0x01, 0, 0x3B]);
    out
}

/// A RIFF WebP holding these chunks.
fn riff(chunks: &[u8]) -> Vec<u8> {
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&((chunks.len() + 4) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(chunks);
    out
}

fn webp_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = kind.to_vec();
    chunk.extend_from_slice(&(data.len() as u32).to_le_bytes());
    chunk.extend_from_slice(data);
    if data.len() % 2 == 1 {
        chunk.push(0);
    }
    chunk
}

/// Extended header: `flags`, a canvas of these sides.
fn vp8x(flags: u8, (width, height): (u32, u32)) -> Vec<u8> {
    let mut data = vec![flags, 0, 0, 0];
    data.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    data.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    webp_chunk(b"VP8X", &data)
}

/// The chunks after the RIFF header of a WebP by `image`.
fn webp_chunks(webp: &[u8]) -> &[u8] {
    &webp[12..]
}

/// A lossless WebP of 8 × 8 whose extended header announces a canvas of
/// `sides`.
pub(super) fn webp_announcing(sides: (u32, u32)) -> Vec<u8> {
    let small = encoded(&solid(8, 8, [0, 0, 0, 0]), ImageFormat::WebP);
    let mut chunks = vp8x(0x10, sides);
    chunks.extend_from_slice(webp_chunks(&small));
    riff(&chunks)
}

/// An animated WebP: one lossless frame per image, all of the canvas's
/// sides.
pub(super) fn animated_webp(frames: &[RgbaImage]) -> Vec<u8> {
    let sides = frames[0].dimensions();
    let mut chunks = vp8x(0x02 | 0x10, sides);
    chunks.extend(webp_chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]));
    for image in frames {
        let mut frame = vec![0; 6];
        frame.extend_from_slice(&(sides.0 - 1).to_le_bytes()[..3]);
        frame.extend_from_slice(&(sides.1 - 1).to_le_bytes()[..3]);
        frame.extend_from_slice(&[100, 0, 0, 0b10]);
        frame.extend_from_slice(webp_chunks(&encoded(image, ImageFormat::WebP)));
        chunks.extend(webp_chunk(b"ANMF", &frame));
    }
    riff(&chunks)
}

/// The rows of `image`, each after its filter byte (none), zlib-compressed
/// by `flate2` in stored blocks.
fn png_data(image: &RgbaImage) -> Vec<u8> {
    let mut rows = Vec::new();
    for row in image.as_raw().chunks(image.width() as usize * 4) {
        rows.push(0);
        rows.extend_from_slice(row);
    }
    let mut zlib = ZlibEncoder::new(Vec::new(), Compression::none());
    zlib.write_all(&rows).unwrap();
    zlib.finish().unwrap()
}

fn png_header(image: &RgbaImage) -> Vec<u8> {
    let mut header = image.width().to_be_bytes().to_vec();
    header.extend_from_slice(&image.height().to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    png_chunk(b"IHDR", &header)
}

/// An RGBA PNG written by hand, its data compressed by `flate2`: another
/// encoder than the server's (choice P5).
pub(super) fn hand_png(image: &RgbaImage) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(png_header(image));
    out.extend(png_chunk(b"IDAT", &png_data(image)));
    out.extend(png_chunk(b"IEND", b""));
    out
}

/// An APNG written by hand: the first image as its default image and first
/// frame, the others as the following frames.
pub(super) fn apng(frames: &[RgbaImage]) -> Vec<u8> {
    let (width, height) = frames[0].dimensions();
    let control = |sequence: u32| {
        let mut data = sequence.to_be_bytes().to_vec();
        for value in [width, height, 0, 0] {
            data.extend_from_slice(&value.to_be_bytes());
        }
        data.extend_from_slice(&[0, 1, 0, 10, 0, 0]);
        png_chunk(b"fcTL", &data)
    };
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(png_header(&frames[0]));
    let mut animation = (frames.len() as u32).to_be_bytes().to_vec();
    animation.extend_from_slice(&0_u32.to_be_bytes());
    out.extend(png_chunk(b"acTL", &animation));
    out.extend(control(0));
    out.extend(png_chunk(b"IDAT", &png_data(&frames[0])));
    let mut sequence = 1;
    for frame in &frames[1..] {
        out.extend(control(sequence));
        let mut data = (sequence + 1).to_be_bytes().to_vec();
        data.extend(png_data(frame));
        out.extend(png_chunk(b"fdAT", &data));
        sequence += 2;
    }
    out.extend(png_chunk(b"IEND", b""));
    out
}

/// A TIFF block, big-endian: orientation `orientation` (6: turned a
/// quarter clockwise) and a GPS block holding a latitude reference.
fn exif(orientation: u16) -> Vec<u8> {
    let mut tiff = b"Exif\0\0MM\0\x2a\0\0\0\x08".to_vec();
    tiff.extend_from_slice(&2_u16.to_be_bytes());
    tiff.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1]);
    tiff.extend_from_slice(&orientation.to_be_bytes());
    tiff.extend_from_slice(&[0, 0]);
    tiff.extend_from_slice(&[0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 38]);
    tiff.extend_from_slice(&0_u32.to_be_bytes());
    tiff.extend_from_slice(&1_u16.to_be_bytes());
    tiff.extend_from_slice(&[0x00, 0x01, 0, 2, 0, 0, 0, 2, b'N', 0, 0, 0]);
    tiff.extend_from_slice(&0_u32.to_be_bytes());
    tiff
}

/// The comment of the JPEG of `exif_jpeg`.
pub(super) const COMMENT: &[u8] = b"SECRET-COMMENT GPS 48.8584,2.2945";

/// A JPEG of 64 × 32, its left half red, with an EXIF block (orientation
/// 6, a GPS block), a comment and a JFIF thumbnail.
pub(super) fn exif_jpeg() -> Vec<u8> {
    let image = RgbImage::from_fn(64, 32, |x, _| {
        if x < 32 {
            image::Rgb([255, 0, 0])
        } else {
            image::Rgb([0, 0, 255])
        }
    });
    let mut thumbnail = b"JFXX\0\x13".to_vec();
    thumbnail.extend_from_slice(&jpeg(&RgbImage::new(4, 4), 50));
    let segments = [(0xE1, exif(6)), (0xE0, thumbnail), (0xFE, COMMENT.to_vec())];
    jpeg_with(&jpeg(&image, 95), &segments)
}

/// Does `haystack` hold `needle`?
pub(super) fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
