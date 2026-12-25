//! Thumbnail of an image (F239, F240): 400 px on its longest side, never
//! enlarged (size chosen by T75), within the protocol's 256 KiB.

use std::sync::Arc;

use disvoice_protocol::{MAX_THUMBNAIL_BYTES, ThumbnailSize};
use image::{DynamicImage, ImageError, RgbaImage};

use super::encode::{flatten, jpeg, png};

/// Longest side of a thumbnail, in pixels (T75).
pub(crate) const THUMBNAIL_SIDE: u32 = 400;

/// JPEG qualities tried in turn until the thumbnail fits in 256 KiB.
const JPEG_QUALITIES: [u8; 3] = [80, 60, 40];

/// What shows through a transparent pixel of a thumbnail in JPEG.
const WHITE: [u8; 3] = [u8::MAX; 3];

/// Encoded thumbnail: a PNG when the image has transparent pixels, a JPEG
/// otherwise; its size is within the protocol's bound.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Thumbnail {
    bytes: Arc<[u8]>,
    size: ThumbnailSize,
}

impl std::fmt::Debug for Thumbnail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Thumbnail({} bytes)", self.bytes.len())
    }
}

impl Thumbnail {
    /// Thumbnail of `image`, or `None` if none fits in 256 KiB.
    pub(crate) fn of(image: &DynamicImage) -> Result<Option<Self>, ImageError> {
        let (width, height) = fit(image.width(), image.height(), THUMBNAIL_SIDE);
        let small = image.thumbnail_exact(width, height).to_rgba8();
        if is_translucent(&small)
            && let Some(thumbnail) = Self::bounded(encode_png(&small)?)
        {
            return Ok(Some(thumbnail));
        }
        let flat = flatten(&small, WHITE);
        for quality in JPEG_QUALITIES {
            if let Some(thumbnail) = Self::bounded(jpeg(&flat, quality)?) {
                return Ok(Some(thumbnail));
            }
        }
        Ok(None)
    }

    fn bounded(bytes: Vec<u8>) -> Option<Self> {
        if bytes.len() as u64 > MAX_THUMBNAIL_BYTES {
            return None;
        }
        let size = ThumbnailSize::new(bytes.len() as u64).ok()?;
        Some(Self {
            bytes: bytes.into(),
            size,
        })
    }

    /// Encoded bytes.
    #[cfg_attr(not(test), expect(dead_code, reason = "read by the upload (T81)"))]
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Encoded bytes, shared with the screens.
    pub(crate) fn shared(&self) -> Arc<[u8]> {
        Arc::clone(&self.bytes)
    }

    /// Size announced to the server.
    pub(crate) fn size(&self) -> ThumbnailSize {
        self.size
    }
}

/// Size of an image of `width` × `height` brought to `max` pixels on its
/// longest side, proportions kept, never enlarged, never zero.
pub(crate) fn fit(width: u32, height: u32, max: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max {
        return (width, height);
    }
    let scale = |side: u32| -> u32 {
        let scaled =
            (u64::from(side) * u64::from(max) + u64::from(longest) / 2) / u64::from(longest);
        // At most `max`: it fits in a `u32`.
        u32::try_from(scaled).unwrap_or(max).max(1)
    };
    (scale(width), scale(height))
}

fn is_translucent(image: &RgbaImage) -> bool {
    image.pixels().any(|pixel| pixel.0[3] < u8::MAX)
}

fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, ImageError> {
    let mut out = Vec::new();
    image.write_with_encoder(png(&mut out))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_keeps_proportions_and_never_enlarges() {
        assert_eq!(fit(2560, 1000, 2560), (2560, 1000));
        assert_eq!(fit(2561, 1000, 2560), (2560, 1000));
        assert_eq!(fit(1000, 2561, 2560), (1000, 2560));
        assert_eq!(fit(8000, 6000, 2560), (2560, 1920));
        assert_eq!(fit(800, 600, 400), (400, 300));
        assert_eq!(fit(300, 200, 400), (300, 200));
        assert_eq!(fit(10_000, 1, 400), (400, 1));
    }

    #[test]
    fn an_opaque_thumbnail_is_a_jpeg_and_a_translucent_one_a_png() {
        let opaque =
            DynamicImage::ImageRgb8(image::RgbImage::from_pixel(800, 600, image::Rgb([9, 9, 9])));
        let thumbnail = Thumbnail::of(&opaque).ok().flatten();
        let thumbnail = thumbnail.as_ref().map(Thumbnail::bytes).unwrap_or_default();
        assert!(thumbnail.starts_with(&[0xFF, 0xD8, 0xFF]));
        let decoded =
            image::load_from_memory(thumbnail).map(|image| (image.width(), image.height()));
        assert_eq!(decoded.ok(), Some((400, 300)));

        let clear = RgbaImage::from_pixel(100, 50, image::Rgba([1, 2, 3, 0]));
        let thumbnail = Thumbnail::of(&DynamicImage::ImageRgba8(clear))
            .ok()
            .flatten();
        let thumbnail = thumbnail.as_ref().map(Thumbnail::bytes).unwrap_or_default();
        assert!(thumbnail.starts_with(b"\x89PNG"));
        let decoded = image::load_from_memory(thumbnail).map(|image| image.to_rgba8());
        let pixel = decoded
            .ok()
            .map(|image| (image.dimensions(), image.get_pixel(0, 0).0[3]));
        assert_eq!(
            pixel,
            Some(((100, 50), 0)),
            "not enlarged, still transparent"
        );
    }

    /// Too heavy at the fastest compression, it lost its transparency.
    #[test]
    fn a_translucent_thumbnail_stays_a_png_when_compression_makes_it_fit() {
        // 4 rows of noise, repeated: 6,400 bytes, 100 times.
        let mut seed = 0x2545_F491_u32;
        let band = RgbaImage::from_fn(400, 4, |_, _| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            image::Rgba(seed.to_le_bytes())
        });
        let image = RgbaImage::from_fn(400, 400, |x, y| *band.get_pixel(x, y % 4));
        let mut fast = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut fast);
        assert!(image.write_with_encoder(encoder).is_ok());
        assert!(fast.len() as u64 > MAX_THUMBNAIL_BYTES, "{}", fast.len());
        let thumbnail = Thumbnail::of(&DynamicImage::ImageRgba8(image))
            .ok()
            .flatten();
        let thumbnail = thumbnail.as_ref().map(Thumbnail::bytes).unwrap_or_default();
        assert!(thumbnail.starts_with(b"\x89PNG"));
    }

    #[test]
    fn noise_still_fits_in_256_kib() {
        let mut seed = 0x2545_F491_u32;
        let noise = RgbaImage::from_fn(400, 400, |_, _| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            image::Rgba(seed.to_le_bytes())
        });
        let thumbnail = Thumbnail::of(&DynamicImage::ImageRgba8(noise))
            .ok()
            .flatten();
        let size = thumbnail
            .as_ref()
            .map(|thumbnail| thumbnail.bytes().len() as u64);
        assert!(
            size.is_some_and(|size| size <= MAX_THUMBNAIL_BYTES),
            "{size:?}"
        );
        assert_eq!(size, thumbnail.map(|thumbnail| thumbnail.size().get()));
    }
}
