//! Preparation of the background image of a theme (F502), given by a
//! stranger: PNG, JPEG or WebP recognised by its first bytes, its weight and
//! its size checked before any pixel is decoded; laid on the background color
//! of the theme, on which it is drawn, reduced, turned upright, and encoded
//! again as a JPEG, which leaves every metadata behind. Pure
//! functions on bytes, slow on a large image: call them on a blocking thread.

use disvoice_protocol::ImageFormat;
use disvoice_theme::{
    ImageProblem, ImageTones, MAX_PREPARED_BYTES, Rgb, check_image_pixels, check_image_weight,
    prepared_size,
};
use image::metadata::Orientation;
use image::{DynamicImage, ImageError, RgbImage};

use crate::files::decode::decode;
use crate::files::encode::{flatten, jpeg};
use crate::files::picture::sniff;

/// Qualities tried in turn, at each size.
const QUALITIES: [u8; 6] = [90, 80, 70, 60, 50, 40];

/// An image that suits, as its file has it.
pub(super) struct Opened {
    pub(super) image: DynamicImage,
    pub(super) orientation: Orientation,
}

/// Checks and decodes the image of a file.
pub(super) fn open(bytes: &[u8]) -> Result<Opened, ImageProblem> {
    check_image_weight(bytes.len() as u64)?;
    let format = match sniff(bytes) {
        Some(ImageFormat::Png) => image::ImageFormat::Png,
        Some(ImageFormat::Jpeg) => image::ImageFormat::Jpeg,
        Some(ImageFormat::Webp) => image::ImageFormat::WebP,
        Some(ImageFormat::Gif) | None => return Err(ImageProblem::NotAnImage),
    };
    let mut size = Ok(());
    let decoded = decode(bytes, format, |width, height| {
        size = check_image_pixels(width, height);
        size.is_ok()
    });
    size?;
    let (image, orientation) = decoded.map_err(|error| {
        tracing::info!("background image refused: {error}");
        ImageProblem::NotAnImage
    })?;
    Ok(Opened { image, orientation })
}

/// The prepared image and its tones: laid on `background`, reduced, upright,
/// and encoded in 1 MiB at most, its quality then its size lowered until it
/// fits.
pub(super) fn prepare(
    opened: Opened,
    background: Rgb,
) -> Result<(Vec<u8>, Option<ImageTones>), ImageError> {
    let Opened { image, orientation } = opened;
    // Before the reduction, that would mix the hidden color of transparent
    // pixels with their neighbours.
    let flat = if image.color().has_alpha() {
        flatten(&image.into_rgba8(), background.components())
    } else {
        image.into_rgb8()
    };
    let mut image = DynamicImage::ImageRgb8(reduce(flat));
    // Reduced before being turned: the turn copies only the small image.
    image.apply_orientation(orientation);
    let image = image.into_rgb8();
    let colors = image.pixels().map(|pixel| {
        let [red, green, blue] = pixel.0;
        Rgb::new(red, green, blue)
    });
    let tones = ImageTones::of(colors);
    Ok((within_weight(image)?, tones))
}

fn reduce(image: RgbImage) -> RgbImage {
    let (width, height) = prepared_size(image.width(), image.height());
    if (width, height) == image.dimensions() {
        image
    } else {
        image::imageops::thumbnail(&image, width, height)
    }
}

fn within_weight(mut image: RgbImage) -> Result<Vec<u8>, ImageError> {
    loop {
        for quality in QUALITIES {
            let bytes = jpeg(&image, quality)?;
            // A single pixel weighs less than a KiB: the loop ends.
            if bytes.len() as u64 <= MAX_PREPARED_BYTES {
                return Ok(bytes);
            }
        }
        let side = |side: u32| (side / 4 * 3).max(1);
        let (width, height) = (side(image.width()), side(image.height()));
        image = image::imageops::thumbnail(&image, width, height);
    }
}
