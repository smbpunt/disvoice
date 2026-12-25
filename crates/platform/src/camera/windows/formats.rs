//! What Media Foundation says of the formats of a camera, and how its images
//! are coded: pure rules. The values are those of its attributes, 0 when it
//! does not say.

use disvoice_client_core::media::{ColorRange, FrameSize};

/// First word of the subtypes, their "FourCC" or a small number.
const NV12: u32 = u32::from_le_bytes(*b"NV12");
pub(super) const MJPG: u32 = u32::from_le_bytes(*b"MJPG");

/// `MFVideoFormat_RGB24`, `ARGB32` and `RGB32`.
const RGB: [u32; 3] = [20, 21, 22];

/// Does the converter of Windows code RGB of this size in BT.601? It chooses
/// by the size, says nothing of it, and ignores the matrix it is asked for
/// (measured by the tests of this folder).
fn is_standard_definition(size: FrameSize) -> bool {
    size.height() <= 576
}

/// Cost of reading a subtype, to choose between formats that are otherwise the
/// same: as is, converted, decoded from an image, or from a video.
pub(super) fn cost(subtype: u32) -> u8 {
    const CONVERTED: [u32; 5] = [
        u32::from_le_bytes(*b"YUY2"),
        u32::from_le_bytes(*b"UYVY"),
        u32::from_le_bytes(*b"I420"),
        u32::from_le_bytes(*b"IYUV"),
        u32::from_le_bytes(*b"YV12"),
    ];
    match subtype {
        NV12 => 0,
        other if CONVERTED.contains(&other) || RGB.contains(&other) => 1,
        MJPG => 2,
        _ => 3,
    }
}

/// `MF_MT_YUV_MATRIX` and `MF_MT_VIDEO_NOMINAL_RANGE` of a format.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Tags {
    pub(super) matrix: u32,
    pub(super) range: u32,
}

/// How the pixels of the images are coded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Coding {
    /// In BT.601, and not in BT.709.
    pub(super) is_bt601: bool,
    pub(super) range: ColorRange,
}

/// Coding of the NV12 images read as `output` from a camera that films in
/// `native`, of subtype `subtype` and size `size`.
pub(super) fn coding(output: Tags, native: Tags, subtype: u32, size: FrameSize) -> Coding {
    let is_rgb = RGB.contains(&subtype);
    // The tags of RGB, if any, are not those of the conversion.
    let native = if is_rgb { Tags::default() } else { native };
    let first = |values: [u32; 2]| values.into_iter().find(|value| *value != 0);
    let is_jpeg = subtype == MJPG;
    Coding {
        // `BT601` and `FCC47`, nearly the same. Not said: BT.709, as
        // documented, except for JPEG, which has only one.
        is_bt601: match first([output.matrix, native.matrix]) {
            Some(matrix) => matches!(matrix, 2 | 7),
            None => is_jpeg || (is_rgb && is_standard_definition(size)),
        },
        range: match first([output.range, native.range]) {
            Some(1) => ColorRange::Full,
            Some(_) => ColorRange::Limited,
            None if is_jpeg => ColorRange::Full,
            None => ColorRange::Limited,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const YUY2: u32 = u32::from_le_bytes(*b"YUY2");
    const BT709: u32 = 1;
    const BT601: u32 = 2;
    const FULL: u32 = 1;
    const LIMITED: u32 = 2;

    #[test]
    fn what_costs_least_to_read_comes_first() {
        let mut subtypes = [u32::from_le_bytes(*b"H264"), MJPG, 22, NV12, YUY2];
        subtypes.sort_by_key(|subtype| cost(*subtype));
        assert_eq!(subtypes[0], NV12);
        assert_eq!(subtypes[3..], [MJPG, u32::from_le_bytes(*b"H264")]);
    }

    #[test]
    fn the_coding_is_that_of_the_output_then_that_of_the_camera() {
        let tags = |matrix, range| Tags { matrix, range };
        let read = |output, native, subtype| {
            let coding = coding(output, native, subtype, FrameSize::FULL_HD);
            (coding.is_bt601, coding.range)
        };
        let old = tags(BT601, LIMITED);
        assert!(read(old, tags(BT709, FULL), YUY2).0);
        assert_eq!(read(tags(0, 0), old, YUY2), (true, ColorRange::Limited));
        assert_eq!(read(tags(0, FULL), old, NV12), (true, ColorRange::Full));
        // Nobody says.
        let nothing = tags(0, 0);
        assert_eq!(read(nothing, nothing, NV12), (false, ColorRange::Limited));
        assert_eq!(read(nothing, nothing, MJPG), (true, ColorRange::Full));
        // RGB has no matrix of its own.
        assert_eq!(read(nothing, old, 22), (false, ColorRange::Limited));
    }
}
