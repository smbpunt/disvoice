//! Images crossing the share chain traits: in-memory NV12 images
//! (capture → encoder, decoder → display) and encoded H.264 images
//! (encoder → network → decoder).
//!
//! NV12: a luma plane (Y) of `width × height` bytes, followed by an
//! interleaved chroma plane (U, V) of `width × height / 2` bytes,
//! with no padding at the end of a row. An implementation whose rows have a
//! larger stride (system buffer) goes through [`VideoFrame::from_planes`].

use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::VideoDefinition;

use super::MediaError;

/// Largest accepted dimension, in pixels (beyond 4K).
pub const MAX_DIMENSION: u32 = 4096;

/// Size of an image: even dimensions (NV12 subsamples the
/// chroma by two), from 2 to [`MAX_DIMENSION`] pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameSize {
    width: u32,
    height: u32,
}

impl FrameSize {
    /// 720p.
    pub const HD: Self = Self {
        width: 1280,
        height: 720,
    };

    /// 1080p.
    pub const FULL_HD: Self = Self {
        width: 1920,
        height: 1080,
    };

    /// 1440p, the ceiling of the "Source" setting (F121).
    pub const QUAD_HD: Self = Self {
        width: 2560,
        height: 1440,
    };

    /// Box of a definition.
    pub fn of(definition: VideoDefinition) -> Self {
        Self::constant(definition.size())
    }

    /// Size of a constant of the protocol, whose sides are even and bounded.
    pub(crate) const fn constant((width, height): (u32, u32)) -> Self {
        Self { width, height }
    }

    /// Validates a size: even dimensions, from 2 to [`MAX_DIMENSION`].
    pub fn new(width: u32, height: u32) -> Result<Self, MediaError> {
        let valid = |side: u32| (2..=MAX_DIMENSION).contains(&side) && side.is_multiple_of(2);
        if valid(width) && valid(height) {
            Ok(Self { width, height })
        } else {
            Err(MediaError::InvalidFrame(
                "dimensions impaires ou hors bornes",
            ))
        }
    }

    /// Width, in pixels.
    pub fn width(self) -> u32 {
        self.width
    }

    /// Height, in pixels.
    pub fn height(self) -> u32 {
        self.height
    }

    /// Number of pixels.
    pub fn pixels(self) -> usize {
        self.width as usize * self.height as usize
    }

    /// Bytes of an NV12 image of this size.
    pub fn nv12_len(self) -> usize {
        self.pixels() * 3 / 2
    }

    /// Largest size that fits in `bounds` while keeping the
    /// proportions, never enlarging (dimensions rounded down to the even
    /// number). A source already smaller keeps its size (F121).
    pub fn fit_within(self, bounds: Self) -> Self {
        if self.width <= bounds.width && self.height <= bounds.height {
            return self;
        }
        // The most constrained side decides; integer computation, without rounding
        // up.
        let (width, height) = if u64::from(self.width) * u64::from(bounds.height)
            >= u64::from(self.height) * u64::from(bounds.width)
        {
            let height = u64::from(self.height) * u64::from(bounds.width) / u64::from(self.width);
            (bounds.width, height as u32)
        } else {
            let width = u64::from(self.width) * u64::from(bounds.height) / u64::from(self.height);
            (width as u32, bounds.height)
        };
        let even = |side: u32| (side & !1).max(2);
        Self {
            width: even(width),
            height: even(height),
        }
    }
}

/// Range of luma and chroma values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorRange {
    /// 16 to 235 (luma): the video standard, that of Media Foundation.
    #[default]
    Limited,
    /// 0 to 255: what ScreenCaptureKit returns (`420f`).
    Full,
}

/// NV12 image in memory, with its capture instant. Cloning it copies no
/// pixel: the preview, the encoders and the repeats share the same planes.
#[derive(Clone, PartialEq, Eq)]
pub struct VideoFrame {
    size: FrameSize,
    range: ColorRange,
    timestamp: Duration,
    data: Arc<Vec<u8>>,
}

impl VideoFrame {
    /// NV12 image without padding: `data` is exactly
    /// [`FrameSize::nv12_len`] bytes. `timestamp` is the capture instant,
    /// counted from the start of the share (the source's monotonic clock).
    pub fn new(
        size: FrameSize,
        range: ColorRange,
        timestamp: Duration,
        data: Vec<u8>,
    ) -> Result<Self, MediaError> {
        if data.len() != size.nv12_len() {
            return Err(MediaError::InvalidFrame("taille des plans NV12"));
        }
        Ok(Self {
            size,
            range,
            timestamp,
            data: Arc::new(data),
        })
    }

    /// Copies an NV12 image whose rows have a stride (`luma_stride`,
    /// `chroma_stride`, in bytes) at least equal to the width, like the
    /// system buffers.
    pub fn from_planes(
        size: FrameSize,
        range: ColorRange,
        timestamp: Duration,
        (luma, luma_stride): (&[u8], usize),
        (chroma, chroma_stride): (&[u8], usize),
    ) -> Result<Self, MediaError> {
        let width = size.width() as usize;
        let height = size.height() as usize;
        let fits = |plane: &[u8], stride: usize, rows: usize| {
            stride >= width
                && rows
                    .checked_mul(stride)
                    .is_some_and(|len| plane.len() >= len)
        };
        if !fits(luma, luma_stride, height) || !fits(chroma, chroma_stride, height / 2) {
            return Err(MediaError::InvalidFrame("NV12 planes too short"));
        }
        let mut data = Vec::with_capacity(size.nv12_len());
        for row in luma.chunks(luma_stride).take(height) {
            data.extend_from_slice(&row[..width]);
        }
        for row in chroma.chunks(chroma_stride).take(height / 2) {
            data.extend_from_slice(&row[..width]);
        }
        Self::new(size, range, timestamp, data)
    }

    /// Size of the image.
    pub fn size(&self) -> FrameSize {
        self.size
    }

    /// Range of the values.
    pub fn range(&self) -> ColorRange {
        self.range
    }

    /// Capture instant, from the start of the share.
    pub fn timestamp(&self) -> Duration {
        self.timestamp
    }

    /// Luma plane (Y), `width × height` bytes.
    pub fn luma(&self) -> &[u8] {
        &self.data[..self.size.pixels()]
    }

    /// Interleaved chroma plane (U, V), `width × height / 2`
    /// bytes.
    pub fn chroma(&self) -> &[u8] {
        &self.data[self.size.pixels()..]
    }

    /// The two planes one after the other.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The same image, at another instant.
    pub(crate) fn with_timestamp(self, timestamp: Duration) -> Self {
        Self { timestamp, ..self }
    }
}

impl std::fmt::Debug for VideoFrame {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VideoFrame")
            .field("size", &self.size)
            .field("range", &self.range)
            .field("timestamp", &self.timestamp)
            .finish_non_exhaustive()
    }
}

/// Kind of an H.264 image: key frame (IDR, preceded by SPS and PPS) or
/// ordinary image, which depends on the previous ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    /// Key frame: decodable alone.
    Key,
    /// Image ordinaire.
    Delta,
}

/// Encoded H.264 image, as it goes on the network: NALs in
/// Annex B format (start codes `00 00 00 01` or `00 00 01`), without B-frames. A
/// key frame (IDR) is preceded by its parameter sets (SPS, PPS), so
/// that a viewer who arrives can decode from it.
#[derive(Clone, PartialEq, Eq)]
pub struct EncodedFrame {
    data: Vec<u8>,
    kind: FrameKind,
    timestamp: Duration,
}

impl EncodedFrame {
    /// Encoded image of kind `kind`. An empty image is refused.
    pub fn new(data: Vec<u8>, kind: FrameKind, timestamp: Duration) -> Result<Self, MediaError> {
        if data.is_empty() {
            return Err(MediaError::InvalidFrame("image encodée vide"));
        }
        Ok(Self {
            data,
            kind,
            timestamp,
        })
    }

    /// Octets Annex B.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Key frame (IDR, with SPS and PPS).
    pub fn is_keyframe(&self) -> bool {
        self.kind == FrameKind::Key
    }

    /// Capture instant of the source image.
    pub fn timestamp(&self) -> Duration {
        self.timestamp
    }

    pub(crate) fn into_data(self) -> Vec<u8> {
        self.data
    }
}

impl std::fmt::Debug for EncodedFrame {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EncodedFrame")
            .field("bytes", &self.data.len())
            .field("kind", &self.kind)
            .field("timestamp", &self.timestamp)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: u32, height: u32) -> FrameSize {
        FrameSize::new(width, height).unwrap()
    }

    #[test]
    fn sizes_are_even_and_bounded() {
        assert!(FrameSize::new(1920, 1080).is_ok());
        assert!(FrameSize::new(1921, 1080).is_err());
        assert!(FrameSize::new(0, 1080).is_err());
        assert!(FrameSize::new(4098, 1080).is_err());
        assert_eq!(size(1920, 1080).nv12_len(), 1920 * 1080 * 3 / 2);
    }

    #[test]
    fn the_sizes_of_the_protocol_are_valid() {
        use disvoice_protocol::{LIGHT_SHARE_SIZE, LIGHT_WEBCAM_SIZE};

        let definitions = [
            VideoDefinition::P480,
            VideoDefinition::P720,
            VideoDefinition::P1080,
            VideoDefinition::P1440,
        ];
        for definition in definitions {
            let (width, height) = definition.size();
            assert_eq!(FrameSize::of(definition), size(width, height));
        }
        for (width, height) in [LIGHT_SHARE_SIZE, LIGHT_WEBCAM_SIZE] {
            assert_eq!(FrameSize::constant((width, height)), size(width, height));
        }
    }

    #[test]
    fn a_source_is_fitted_without_upscaling() {
        // 4K 16:9 → 1080p ; 21:9 → largeur pleine ; portrait → hauteur pleine.
        assert_eq!(
            size(3840, 2160).fit_within(FrameSize::FULL_HD),
            FrameSize::FULL_HD
        );
        assert_eq!(
            size(3440, 1440).fit_within(FrameSize::FULL_HD),
            size(1920, 802)
        );
        assert_eq!(
            size(1080, 1920).fit_within(FrameSize::FULL_HD),
            size(606, 1080)
        );
        // A smaller window keeps its size (F121).
        assert_eq!(
            size(1280, 720).fit_within(FrameSize::FULL_HD),
            size(1280, 720)
        );
        assert_eq!(
            size(2560, 1600).fit_within(FrameSize::QUAD_HD),
            size(2304, 1440)
        );
    }

    #[test]
    fn planes_with_a_stride_are_copied_row_by_row() {
        let size = size(4, 2);
        let luma = [1, 2, 3, 4, 0, 0, 5, 6, 7, 8, 0, 0];
        let chroma = [9, 10, 11, 12, 0, 0];
        let frame = VideoFrame::from_planes(
            size,
            ColorRange::Full,
            Duration::ZERO,
            (&luma, 6),
            (&chroma, 6),
        )
        .unwrap();
        assert_eq!(frame.luma(), &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(frame.chroma(), &[9, 10, 11, 12]);
        let short = VideoFrame::from_planes(
            size,
            ColorRange::Full,
            Duration::ZERO,
            (&luma[..10], 6),
            (&chroma, 6),
        );
        assert!(short.is_err());
        assert!(VideoFrame::new(size, ColorRange::Full, Duration::ZERO, vec![0; 11]).is_err());
        assert!(EncodedFrame::new(Vec::new(), FrameKind::Key, Duration::ZERO).is_err());
    }
}
