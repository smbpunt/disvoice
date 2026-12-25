//! Pictures of the measuring thread, made in memory: 200 thumbnails of
//! at most 400 px, JPEG and PNG in turn, a 2560 px photo for the viewer
//! and an animated GIF.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;

use disvoice_protocol::FileId;
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, DynamicImage, Frame, ImageFormat, RgbImage};

use crate::app::model::transfers::pictures::FetchPart;
use crate::files::picture_id::PictureId;

/// Messages of the thread, each with one image.
pub(super) const THREAD_LEN: u64 = 200;
/// Sides of the whole photo the viewer opens.
pub(super) const WHOLE: (u32, u32) = (2560, 1600);
/// Frames of the animated GIF.
const GIF_FRAMES: u32 = 24;

/// Sides of the thumbnail of message `index` (from 0): four shapes in
/// turn, the longest side 400 px.
pub(super) fn thumbnail_sides(index: u64) -> (u32, u32) {
    match index % 4 {
        0 => (400, 300),
        1 => (300, 400),
        2 => (400, 400),
        _ => (400, 225),
    }
}

/// Is message `index` the GIF of the thread?
pub(super) fn is_gif(index: u64, with_gif: bool) -> bool {
    with_gif && index + 1 == THREAD_LEN
}

/// Bytes served for each file and part.
pub(super) struct Assets {
    thumbnails: HashMap<FileId, Arc<[u8]>>,
    wholes: HashMap<FileId, Arc<[u8]>>,
}

impl Assets {
    /// Every picture of the thread; slow (encoding): to call off the
    /// engine's task.
    pub(super) fn make(files: &[FileId], with_gif: bool) -> Result<Self, image::ImageError> {
        let mut thumbnails = HashMap::new();
        let mut wholes = HashMap::new();
        for (index, file) in (0..).zip(files) {
            let (width, height) = thumbnail_sides(index);
            let format = if index % 2 == 0 {
                ImageFormat::Jpeg
            } else {
                ImageFormat::Png
            };
            let format = if is_gif(index, with_gif) {
                ImageFormat::Png
            } else {
                format
            };
            thumbnails.insert(*file, encode(pattern(width, height, index), format)?);
        }
        if let Some(last) = files.last() {
            let whole = if with_gif {
                animated(400, 300)?
            } else {
                let (width, height) = WHOLE;
                encode(pattern(width, height, 7), ImageFormat::Jpeg)?
            };
            wholes.insert(*last, whole);
        }
        Ok(Self { thumbnails, wholes })
    }

    /// Bytes of `file` for `part`, if made.
    pub(super) fn get(&self, picture: &PictureId, part: FetchPart) -> Option<Arc<[u8]>> {
        let file = picture.file()?;
        let table = match part {
            FetchPart::Thumbnail => &self.thumbnails,
            FetchPart::Whole => &self.wholes,
        };
        table.get(&file).cloned()
    }
}

/// A picture that compresses like a photo would not: gradients and
/// fine stripes that differ from one picture to the next.
fn pattern(width: u32, height: u32, seed: u64) -> RgbImage {
    let seed = (seed % 251) as u32;
    RgbImage::from_fn(width, height, |x, y| {
        let wave = (x.wrapping_mul(7) ^ y.wrapping_mul(13)).wrapping_add(seed * 31);
        image::Rgb([
            (x * 255 / width.max(1)) as u8 ^ (wave as u8 & 0x1f),
            (y * 255 / height.max(1)) as u8,
            (wave >> 2) as u8,
        ])
    })
}

fn encode(picture: RgbImage, format: ImageFormat) -> Result<Arc<[u8]>, image::ImageError> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(picture).write_to(&mut bytes, format)?;
    Ok(Arc::from(bytes.into_inner()))
}

/// An endless GIF of `GIF_FRAMES` frames of 40 ms.
fn animated(width: u32, height: u32) -> Result<Arc<[u8]>, image::ImageError> {
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut bytes, 30);
        encoder.set_repeat(Repeat::Infinite)?;
        for index in 0..GIF_FRAMES {
            let picture = DynamicImage::ImageRgb8(pattern(width, height, u64::from(index)));
            let frame = Frame::from_parts(
                picture.into_rgba8(),
                0,
                0,
                Delay::from_numer_denom_ms(40, 1),
            );
            encoder.encode_frame(frame)?;
        }
    }
    Ok(Arc::from(bytes))
}

/// T188: a background picture, as a JPEG.
pub(super) fn background(width: u32, height: u32, seed: u64) -> Option<Arc<[u8]>> {
    encode(pattern(width, height, seed), ImageFormat::Jpeg).ok()
}
