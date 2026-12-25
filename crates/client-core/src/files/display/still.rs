//! A still picture decoded for the screen: a thumbnail in the thread, the
//! whole image in the viewer. The size is checked on the header, before
//! the pixels are allocated: dimensions announced by the sender are never
//! trusted, nor those of the file itself.

use std::io::Cursor;

use image::{Frame, ImageDecoder, ImageReader, Limits};

use super::{DisplayError, to_bgra};

/// Bytes a decoded still picture takes per pixel (RGBA).
const STILL_BYTES_PER_PIXEL: u64 = 4;
/// Bytes a playing GIF takes per pixel in its decoder, with a margin:
/// 512×512 at most for a thumbnail.
const ANIMATION_BYTES_PER_PIXEL: u64 = 16;

/// What a picture is decoded for, which bounds its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureUse {
    /// A thumbnail of the thread, about 400 px on its longest side.
    Thumbnail,
    /// The whole image, in the viewer only (F241, F242).
    Viewer,
}

/// Greatest size of a still picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StillBounds {
    /// Longest side accepted, in pixels.
    max_side: u32,
    /// Decoded bytes accepted (4 per pixel), allocations of the decoder
    /// included.
    max_bytes: u64,
}

impl StillBounds {
    /// Bounds of a picture of this longest side and of this many pixels at
    /// most.
    #[cfg_attr(not(feature = "share"), expect(dead_code, reason = "themes only"))]
    pub(crate) const fn of_pixels(max_side: u32, max_pixels: u64) -> Self {
        Self {
            max_side,
            max_bytes: max_pixels * STILL_BYTES_PER_PIXEL,
        }
    }

    fn hold(self, width: u64, height: u64, bytes_per_pixel: u64) -> bool {
        let side = u64::from(self.max_side);
        let bytes = u128::from(width) * u128::from(height) * u128::from(bytes_per_pixel);
        width <= side && height <= side && bytes <= u128::from(self.max_bytes)
    }

    /// Limits handed to the decoder.
    fn limits(self) -> Limits {
        let mut limits = Limits::default();
        limits.max_image_width = Some(self.max_side);
        limits.max_image_height = Some(self.max_side);
        limits.max_alloc = Some(self.max_bytes);
        limits
    }
}

impl PictureUse {
    const fn bounds(self) -> StillBounds {
        match self {
            Self::Thumbnail => StillBounds {
                max_side: 1_024,
                max_bytes: 4 * 1024 * 1024,
            },
            Self::Viewer => StillBounds {
                max_side: 8_192,
                max_bytes: 64 * 1024 * 1024,
            },
        }
    }

    /// Can a still picture of these sides be decoded for this use? Asked
    /// on the dimensions the sender announced, before anything is
    /// fetched, then on the file's own, read on its header, before any
    /// pixel is decoded.
    pub fn holds(self, width: u64, height: u64) -> bool {
        self.bounds().hold(width, height, STILL_BYTES_PER_PIXEL)
    }

    /// Can a GIF of these sides be played for this use? Its decoder keeps
    /// the canvas, the frame and the one it composes. Asked on the
    /// announced sides, then on the file's own canvas.
    pub fn plays(self, width: u64, height: u64) -> bool {
        self.bounds().hold(width, height, ANIMATION_BYTES_PER_PIXEL)
    }

    /// Limits handed to the decoder.
    pub(super) fn limits(self) -> Limits {
        self.bounds().limits()
    }
}

/// Decodes a PNG, JPEG, WebP or the first frame of a GIF into one BGRA
/// frame for the screen. A GIF is never decoded whole here.
pub fn decode_still(bytes: &[u8], usage: PictureUse) -> Result<Frame, DisplayError> {
    decode_within(bytes, usage.bounds())
}

/// The same, for a picture of these bounds.
pub(crate) fn decode_within(bytes: &[u8], bounds: StillBounds) -> Result<Frame, DisplayError> {
    let decoder = opened(bytes, bounds)?;
    let image = image::DynamicImage::from_decoder(decoder).map_err(DisplayError::of)?;
    let mut pixels = image.into_rgba8();
    to_bgra(&mut pixels);
    Ok(Frame::new(pixels))
}

/// Width and height the header of a picture gives, if they hold in these
/// bounds; no pixel is decoded.
#[cfg_attr(not(feature = "share"), expect(dead_code, reason = "themes only"))]
pub(crate) fn sides_within(bytes: &[u8], bounds: StillBounds) -> Result<(u32, u32), DisplayError> {
    Ok(opened(bytes, bounds)?.dimensions())
}

/// The decoder of a picture whose header holds in these bounds.
fn opened(bytes: &[u8], bounds: StillBounds) -> Result<impl ImageDecoder, DisplayError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| DisplayError::Unreadable(error.to_string()))?;
    reader.limits(bounds.limits());
    let decoder = reader.into_decoder().map_err(DisplayError::of)?;
    // The file's own sides, counted in RGBA: the decoder's limit counts
    // its native type (a grey PNG takes a quarter of what it becomes).
    let (width, height) = decoder.dimensions();
    if !bounds.hold(u64::from(width), u64::from(height), STILL_BYTES_PER_PIXEL) {
        return Err(DisplayError::TooLarge);
    }
    Ok(decoder)
}

#[cfg(test)]
mod tests {
    use image::{ImageFormat, Rgba, RgbaImage};

    use super::*;

    pub(crate) fn encoded(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        let image = RgbaImage::from_pixel(width, height, Rgba([10, 20, 30, 255]));
        let mut bytes = Cursor::new(Vec::new());
        match format {
            ImageFormat::Jpeg => image::DynamicImage::ImageRgba8(image)
                .into_rgb8()
                .write_to(&mut bytes, format),
            _ => image.write_to(&mut bytes, format),
        }
        .unwrap_or_else(|error| panic!("{error}"));
        bytes.into_inner()
    }

    #[test]
    fn a_thumbnail_comes_out_in_bgra_order() {
        let frame = decode_still(&encoded(40, 30, ImageFormat::Png), PictureUse::Thumbnail)
            .unwrap_or_else(|error| panic!("{error}"));
        let buffer = frame.buffer();
        assert_eq!((buffer.width(), buffer.height()), (40, 30));
        assert_eq!(buffer.get_pixel(0, 0).0, [30, 20, 10, 255]);
    }

    #[test]
    fn a_jpeg_decodes_too() {
        let frame = decode_still(&encoded(16, 16, ImageFormat::Jpeg), PictureUse::Viewer);
        assert!(frame.is_ok());
    }

    /// A thumbnail larger than a thumbnail can be is refused before its
    /// pixels are allocated; the viewer takes it.
    #[test]
    fn a_picture_beyond_its_use_is_refused() {
        let wide = encoded(2_000, 10, ImageFormat::Png);
        assert!(matches!(
            decode_still(&wide, PictureUse::Thumbnail),
            Err(DisplayError::TooLarge)
        ));
        assert!(decode_still(&wide, PictureUse::Viewer).is_ok());
    }

    #[test]
    fn garbage_is_unreadable() {
        assert!(matches!(
            decode_still(b"not a picture", PictureUse::Viewer),
            Err(DisplayError::Unreadable(_))
        ));
        let mut truncated = encoded(64, 64, ImageFormat::Png);
        truncated.truncate(40);
        assert!(decode_still(&truncated, PictureUse::Thumbnail).is_err());
    }

    /// A grey PNG, whose own sides are not the announced ones.
    fn grey(width: u32, height: u32) -> Vec<u8> {
        let image = image::GrayImage::new(width, height);
        let mut bytes = Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, ImageFormat::Png)
            .unwrap_or_else(|error| panic!("{error}"));
        bytes.into_inner()
    }

    /// The file's own sides decide, counted in RGBA: a grey picture of
    /// 4,096 × 4,097 (a quarter of the limit in its native type) is
    /// refused before decoding, 4,096 × 4,096 is shown.
    #[test]
    fn the_file_s_own_sides_are_bounded_in_rgba() {
        assert!(matches!(
            decode_still(&grey(4_096, 4_097), PictureUse::Viewer),
            Err(DisplayError::TooLarge)
        ));
        assert!(decode_still(&grey(4_096, 4_096), PictureUse::Viewer).is_ok());
    }
}
