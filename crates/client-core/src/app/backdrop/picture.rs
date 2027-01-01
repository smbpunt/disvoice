//! Background image of a theme (F502), as the model gives it to the
//! interface: the prepared file, which weighs 1 MiB at most, decoded by the
//! view that draws it. The pixels, 15 MB, are thus in memory only once beside
//! the texture.

use std::fmt;
use std::sync::Arc;

use disvoice_theme::{ImageTones, MAX_PREPARED_PIXELS, MAX_PREPARED_SIDE, Rgb};
use image::Frame;

use crate::files::display::{DisplayError, StillBounds, decode_within, sides_within};

/// Bounds of a prepared image (X8), in decoded bytes.
const BOUNDS: StillBounds = StillBounds::of_pixels(MAX_PREPARED_SIDE, MAX_PREPARED_PIXELS);

/// The prepared image of the applied theme.
#[derive(Clone)]
pub struct BackdropPicture(Arc<[u8]>);

impl BackdropPicture {
    /// Image whose file, already prepared, is `bytes`. The model gives the
    /// same one as long as the image does not change: that is how two are
    /// compared.
    pub fn new(bytes: Arc<[u8]>) -> Self {
        Self(bytes)
    }

    /// Is it the same image, whether it is the same one in memory or not?
    pub(crate) fn same_file(&self, other: &Self) -> bool {
        self.0 == other.0
    }

    /// Its file.
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// Its file, to send it without a copy.
    pub(crate) fn shared(&self) -> Arc<[u8]> {
        Arc::clone(&self.0)
    }

    /// Width and height its header gives, those of a prepared image at most;
    /// no pixel is decoded.
    pub(crate) fn sides(&self) -> Result<(u32, u32), DisplayError> {
        sides_within(&self.0, BOUNDS)
    }

    /// Its pixels, in BGRA. One larger than a prepared image, or damaged, is
    /// refused: before any pixel is decoded for the first.
    pub fn decode(&self) -> Result<Frame, DisplayError> {
        decode_within(&self.0, BOUNDS)
    }
}

/// Lightest and darkest colors of a decoded background image (F617). Reads
/// every pixel: call it off the interface thread.
pub fn frame_tones(frame: &Frame) -> Option<ImageTones> {
    let pixels = frame.buffer().pixels();
    ImageTones::of(pixels.map(|pixel| {
        let [blue, green, red, _] = pixel.0;
        Rgb::new(red, green, blue)
    }))
}

impl PartialEq for BackdropPicture {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for BackdropPicture {}

impl fmt::Debug for BackdropPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Its weight alone: the bytes would fill the logs.
        f.debug_tuple(stringify!(BackdropPicture))
            .field(&self.0.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use disvoice_theme::prepared_size;
    use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

    use super::*;

    fn picture(width: u32, height: u32, format: ImageFormat) -> BackdropPicture {
        let image = RgbaImage::from_pixel(width, height, Rgba([10, 20, 30, 255]));
        let image = DynamicImage::ImageRgba8(image);
        let mut bytes = Cursor::new(Vec::new());
        match format {
            ImageFormat::Jpeg => image.into_rgb8().write_to(&mut bytes, format),
            _ => image.write_to(&mut bytes, format),
        }
        .unwrap();
        BackdropPicture::new(bytes.into_inner().into())
    }

    /// F502, X8: whatever has been prepared is shown, at the bounds included.
    #[test]
    fn a_prepared_image_is_shown() {
        for (width, height) in [(2_560, 1_440), (1_920, 1_920), (1_440, 2_560), (1, 1)] {
            assert_eq!(prepared_size(width, height), (width, height));
            for format in [ImageFormat::Png, ImageFormat::Jpeg] {
                let frame = picture(width, height, format).decode();
                let frame = frame.unwrap_or_else(|error| panic!("{width} {format:?}: {error}"));
                let sides = (frame.buffer().width(), frame.buffer().height());
                assert_eq!(sides, (width, height), "{format:?}");
            }
        }
        let frame = picture(2, 2, ImageFormat::Png).decode().unwrap();
        assert_eq!(frame.buffer().get_pixel(0, 0).0, [30, 20, 10, 255]);
        let only = Rgb::new(10, 20, 30);
        let tones = frame_tones(&frame).unwrap();
        assert_eq!((tones.lightest, tones.darkest), (only, only));
    }

    /// X8: nothing larger, by its side or by its pixels, nor a damaged file.
    #[test]
    fn a_larger_image_is_refused() {
        for (width, height) in [(2_561, 10), (10, 2_561), (1_921, 1_920), (2_560, 1_441)] {
            let refused = picture(width, height, ImageFormat::Png).decode();
            assert!(
                matches!(refused, Err(DisplayError::TooLarge)),
                "{width} × {height}"
            );
        }
        let BackdropPicture(whole) = picture(64, 64, ImageFormat::Png);
        for bytes in [&whole[..40], b"not an image", b""] {
            let damaged = BackdropPicture::new(bytes.into()).decode();
            assert!(matches!(damaged, Err(DisplayError::Unreadable(_))));
        }
    }

    #[test]
    fn a_picture_is_the_same_only_as_itself() {
        let picture = BackdropPicture::new(vec![1, 2, 3].into());
        assert_eq!(picture, picture.clone());
        assert_ne!(picture, BackdropPicture::new(vec![1, 2, 3].into()));
    }
}
