//! A profile picture shown as an avatar (F160, F300), as retained by the
//! T100 prototype (fallbacks 1 and 2): decoded at twice its drawn
//! diameter, one image per member and per size. A received picture is
//! first judged on its header, never trusted: neither PNG, JPEG nor WebP,
//! or larger than a thumbnail may be (P3: 1,024 px, 4 MiB decoded), it
//! is refused before any pixel is decoded.

use std::io::Cursor;

use disvoice_protocol::ImageFormat;
use image::imageops::FilterType;
use image::{DynamicImage, Frame, ImageDecoder as _, ImageReader};

use super::{DisplayError, PictureUse, to_bgra};
use crate::files::picture::sniff;

/// Largest side a picture is decoded to: twice the largest avatar.
const MAX_DECODED_SIDE: u32 = 512;

/// Side, in pixels, a picture drawn in a circle of `diameter` points is
/// decoded to: twice its diameter, rounded up, from 1 to 512.
pub fn photo_side(diameter: f32) -> u32 {
    let side = (diameter * 2.).ceil();
    if side.is_nan() || side < 1. {
        1
    } else if side >= MAX_DECODED_SIDE as f32 {
        MAX_DECODED_SIDE
    } else {
        // Between 1 and 512: the conversion is exact.
        side as u32
    }
}

/// Is `bytes` a picture an avatar may show, by its first bytes and the
/// sides its header announces? Nothing is decoded.
pub(crate) fn photo_fits(bytes: &[u8]) -> bool {
    let Some(format) = still_format(bytes) else {
        return false;
    };
    let Ok(decoder) = ImageReader::with_format(Cursor::new(bytes), format).into_decoder() else {
        return false;
    };
    let (width, height) = decoder.dimensions();
    PictureUse::Thumbnail.holds(u64::from(width), u64::from(height))
}

/// The decoder's format of a PNG, JPEG or WebP; a GIF or anything else is
/// not a profile picture (F297).
fn still_format(bytes: &[u8]) -> Option<image::ImageFormat> {
    match sniff(bytes)? {
        ImageFormat::Png => Some(image::ImageFormat::Png),
        ImageFormat::Jpeg => Some(image::ImageFormat::Jpeg),
        ImageFormat::Webp => Some(image::ImageFormat::WebP),
        ImageFormat::Gif => None,
    }
}

/// Backdrop of a picture's transparent parts: a mid grey, the same in
/// light and dark, so that a decoded picture always hides the initials
/// drawn under it (F300).
pub const PHOTO_BACKDROP: [u8; 3] = [128, 128, 128];

/// Decodes a profile picture into one opaque BGRA square of `side`
/// pixels at most, cropped around its centre: what an avatar of half that
/// diameter draws. A smaller picture is not enlarged; its transparent
/// parts lie on [`PHOTO_BACKDROP`].
pub fn decode_photo(bytes: &[u8], side: u32) -> Result<Frame, DisplayError> {
    let format = still_format(bytes)
        .ok_or_else(|| DisplayError::Unreadable("not a profile picture".to_owned()))?;
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(PictureUse::Thumbnail.limits());
    let decoder = reader.into_decoder().map_err(DisplayError::of)?;
    let (width, height) = decoder.dimensions();
    if !PictureUse::Thumbnail.holds(u64::from(width), u64::from(height)) {
        return Err(DisplayError::TooLarge);
    }
    let image = DynamicImage::from_decoder(decoder).map_err(DisplayError::of)?;
    let square = width.min(height).min(side.max(1));
    let image = if (width, height) == (square, square) {
        image
    } else {
        image.resize_to_fill(square, square, FilterType::Triangle)
    };
    let mut pixels = image.into_rgba8();
    for pixel in pixels.pixels_mut() {
        let alpha = u32::from(pixel.0[3]);
        for (channel, back) in pixel.0.iter_mut().zip(PHOTO_BACKDROP) {
            let mixed = u32::from(*channel) * alpha + u32::from(back) * (255 - alpha) + 127;
            *channel = u8::try_from(mixed / 255).unwrap_or(u8::MAX);
        }
        pixel.0[3] = u8::MAX;
    }
    to_bgra(&mut pixels);
    Ok(Frame::new(pixels))
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;

    fn encoded(width: u32, height: u32, format: image::ImageFormat) -> Vec<u8> {
        let image = RgbaImage::from_pixel(width, height, Rgba([10, 20, 30, 255]));
        let mut bytes = Cursor::new(Vec::new());
        match format {
            image::ImageFormat::Jpeg => DynamicImage::ImageRgba8(image)
                .into_rgb8()
                .write_to(&mut bytes, format),
            _ => image.write_to(&mut bytes, format),
        }
        .unwrap_or_else(|error| panic!("{error}"));
        bytes.into_inner()
    }

    #[test]
    fn the_side_is_twice_the_diameter() {
        assert_eq!(photo_side(36.), 72);
        assert_eq!(photo_side(31.5), 63);
        assert_eq!(photo_side(0.), 1);
        assert_eq!(photo_side(f32::NAN), 1);
        assert_eq!(photo_side(1_000.), 512);
    }

    /// A picture of 256 px drawn in 36 points is decoded to 72 px; a
    /// smaller one is not enlarged; a rectangle becomes a square.
    #[test]
    fn a_photo_is_decoded_to_its_drawn_size() {
        let frame = decode_photo(&encoded(256, 256, image::ImageFormat::Jpeg), 72)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((frame.buffer().width(), frame.buffer().height()), (72, 72));
        let small = decode_photo(&encoded(40, 40, image::ImageFormat::Png), 72)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((small.buffer().width(), small.buffer().height()), (40, 40));
        assert_eq!(small.buffer().get_pixel(0, 0).0, [30, 20, 10, 255]);
        let wide = decode_photo(&encoded(300, 100, image::ImageFormat::Png), 72)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((wide.buffer().width(), wide.buffer().height()), (72, 72));
    }

    /// A transparent picture lies on the grey backdrop: every pixel is
    /// opaque, the initials under it never show through.
    #[test]
    fn a_transparent_photo_is_made_opaque() {
        let mut image = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 0]));
        image.put_pixel(1, 1, Rgba([255, 0, 0, 128]));
        let mut bytes = Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap_or_else(|error| panic!("{error}"));
        let frame = decode_photo(bytes.get_ref(), 72).unwrap_or_else(|error| panic!("{error}"));
        let pixels = frame.buffer();
        assert!(pixels.pixels().all(|pixel| pixel.0[3] == 255));
        assert_eq!(pixels.get_pixel(0, 0).0, [128, 128, 128, 255]);
        assert_eq!(pixels.get_pixel(1, 1).0, [64, 64, 192, 255]);
    }

    /// Judged on its header: a picture announcing more than a thumbnail
    /// may hold, a GIF or garbage are refused.
    #[test]
    fn a_photo_is_judged_on_its_header() {
        assert!(photo_fits(&encoded(256, 256, image::ImageFormat::Png)));
        assert!(photo_fits(&encoded(256, 256, image::ImageFormat::WebP)));
        assert!(!photo_fits(&encoded(2_000, 10, image::ImageFormat::Png)));
        assert!(!photo_fits(&encoded(8, 8, image::ImageFormat::Gif)));
        assert!(!photo_fits(b"\x89PNG\r\n\x1a\nnot really"));
        assert!(matches!(
            decode_photo(&encoded(2_000, 10, image::ImageFormat::Png), 72),
            Err(DisplayError::TooLarge)
        ));
        assert!(decode_photo(&encoded(8, 8, image::ImageFormat::Gif), 72).is_err());
    }
}
