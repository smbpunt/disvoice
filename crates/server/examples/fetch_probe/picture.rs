//! Picture: signature, sides before decoding, decode, reduce, re-encode.

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};

pub const MAX_SIDE: u32 = 8192;
pub const MAX_PIXELS: u64 = 16_000_000;
pub const MAX_DECODED: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Png,
    Jpeg,
    Webp,
    Gif,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    Signature,
    Dimensions(u32, u32),
    Decode(String),
    Encode,
}

pub fn sniff(b: &[u8]) -> Option<Kind> {
    if b.len() < 12 {
        return None;
    }
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Kind::Png)
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Kind::Jpeg)
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some(Kind::Gif)
    } else if b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        Some(Kind::Webp)
    } else {
        None
    }
}

fn check(w: u32, h: u32, bytes: u64) -> Result<(), Refused> {
    let px = u64::from(w) * u64::from(h);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || px > MAX_PIXELS || bytes > MAX_DECODED {
        return Err(Refused::Dimensions(w, h));
    }
    Ok(())
}

/// Sides read from the header only (no pixel decoded).
pub fn sides(b: &[u8]) -> Result<(Kind, u32, u32), Refused> {
    let kind = sniff(b).ok_or(Refused::Signature)?;
    if kind == Kind::Gif {
        let mut o = gif::DecodeOptions::new();
        o.set_color_output(gif::ColorOutput::RGBA);
        let d = o
            .read_info(Cursor::new(b))
            .map_err(|e| Refused::Decode(e.to_string()))?;
        return Ok((kind, u32::from(d.width()), u32::from(d.height())));
    }
    let d = decoder(b, kind, u64::MAX)?;
    let (w, h) = d.dimensions();
    Ok((kind, w, h))
}

fn decoder(b: &[u8], kind: Kind, max_alloc: u64) -> Result<Box<dyn ImageDecoder + '_>, Refused> {
    let fmt = match kind {
        Kind::Png => ImageFormat::Png,
        Kind::Jpeg => ImageFormat::Jpeg,
        Kind::Webp => ImageFormat::WebP,
        Kind::Gif => unreachable!(),
    };
    let mut reader = ImageReader::with_format(Cursor::new(b), fmt);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(max_alloc);
    reader.limits(limits);
    let d = reader
        .into_decoder()
        .map_err(|e| Refused::Decode(e.to_string()))?;
    Ok(Box::new(d))
}

pub fn decode(b: &[u8], max_alloc: u64) -> Result<DynamicImage, Refused> {
    let kind = sniff(b).ok_or(Refused::Signature)?;
    if kind == Kind::Gif {
        return gif_first(b).map(DynamicImage::ImageRgba8);
    }
    let mut d = decoder(b, kind, max_alloc)?;
    let (w, h) = d.dimensions();
    check(w, h, d.total_bytes())?;
    let orientation = d
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(d).map_err(|e| Refused::Decode(e.to_string()))?;
    img.apply_orientation(orientation);
    Ok(img)
}

fn gif_first(b: &[u8]) -> Result<RgbaImage, Refused> {
    let e = |e: gif::DecodingError| Refused::Decode(e.to_string());
    let mut o = gif::DecodeOptions::new();
    o.set_color_output(gif::ColorOutput::RGBA);
    o.set_memory_limit(gif::MemoryLimit::Bytes(
        std::num::NonZeroU64::new(1 << 20).unwrap(),
    ));
    let mut d = o.read_info(Cursor::new(b)).map_err(e)?;
    let (sw, sh) = (u32::from(d.width()), u32::from(d.height()));
    check(sw, sh, u64::from(sw) * u64::from(sh) * 4)?;
    let f = d
        .next_frame_info()
        .map_err(e)?
        .ok_or(Refused::Decode("no frame".into()))?;
    let (l, t, fw, fh) = (
        u32::from(f.left),
        u32::from(f.top),
        u32::from(f.width),
        u32::from(f.height),
    );
    check(fw, fh, u64::from(fw) * u64::from(fh) * 4)?;
    let mut frame = RgbaImage::new(fw, fh);
    d.read_into_buffer(&mut frame).map_err(e)?;
    if (l, t, fw, fh) == (0, 0, sw, sh) {
        return Ok(frame);
    }
    let mut screen = RgbaImage::new(sw, sh);
    for (x, y, p) in frame.enumerate_pixels() {
        if x + l < sw && y + t < sh {
            screen.put_pixel(x + l, y + t, *p);
        }
    }
    Ok(screen)
}

pub struct Out {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub png: bool,
}

/// Reduced to `side` (never enlarged), JPEG, or PNG with transparency,
/// within `max_bytes` (smaller sides if needed).
pub fn fit(img: &DynamicImage, side: u32, max_bytes: usize) -> Result<Out, Refused> {
    let first = if img.width() > side || img.height() > side {
        img.thumbnail(side, side)
    } else {
        img.clone()
    };
    let alpha = first.color().has_alpha() && first.to_rgba8().pixels().any(|p| p.0[3] < 255);
    let img = &first;
    let mut side = side;
    while side >= 16 {
        let small = if img.width() > side || img.height() > side {
            img.thumbnail(side, side)
        } else {
            img.clone()
        };
        if alpha {
            let mut v = Vec::new();
            small
                .to_rgba8()
                .write_with_encoder(PngEncoder::new(&mut v))
                .map_err(|_| Refused::Encode)?;
            if v.len() <= max_bytes {
                return Ok(Out {
                    bytes: v,
                    width: small.width(),
                    height: small.height(),
                    png: true,
                });
            }
        } else {
            for q in [80, 60, 40] {
                let mut v = Vec::new();
                small
                    .to_rgb8()
                    .write_with_encoder(JpegEncoder::new_with_quality(&mut v, q))
                    .map_err(|_| Refused::Encode)?;
                if v.len() <= max_bytes {
                    return Ok(Out {
                        bytes: v,
                        width: small.width(),
                        height: small.height(),
                        png: false,
                    });
                }
            }
        }
        side = side * 7 / 10;
    }
    Err(Refused::Encode)
}

pub fn thumbnail(b: &[u8], max_alloc: u64) -> Result<Out, Refused> {
    let img = decode(b, max_alloc)?;
    fit(&img, 400, 256 * 1024)
}
