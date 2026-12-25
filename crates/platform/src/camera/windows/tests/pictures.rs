//! The picture filmed by the cameras made up for the tests: four plain
//! quarters, in each format a camera may give it, and how it is read back.

use disvoice_client_core::media::{ColorRange, VideoFrame};
use windows::Win32::Media::MediaFoundation::{
    MFVideoFormat_MJPG, MFVideoFormat_NV12, MFVideoFormat_RGB32, MFVideoFormat_YUY2,
};
use windows::core::GUID;

use super::fake::Shown;
use crate::camera::matrix::tests::{BT601, BT709, code};

pub(super) const SIZE: (u32, u32) = (320, 240);

/// The same picture, stretched: the system may choose its colours by the size.
pub(super) const HD: (u32, u32) = (1280, 720);

/// Colours of the picture: top left, top right, bottom left, bottom right.
pub(super) const QUARTERS: [[f64; 3]; 4] = [
    [180.0, 60.0, 50.0],
    [60.0, 160.0, 70.0],
    [50.0, 70.0, 180.0],
    [224.0, 171.0, 138.0],
];

/// The same picture, as a webcam compresses it: 360 rows, which are not a whole
/// number of the blocks of a decoder, like 1080.
const JPEG_SIZE: (u32, u32) = (640, 360);
pub(super) const JPEG: &[u8] = include_bytes!("quarters.jpg");

pub(super) fn unit(colour: [f64; 3]) -> [f64; 3] {
    colour.map(|value| value / 255.0)
}

pub(super) fn quarter((x, y): (u32, u32), (width, height): (u32, u32)) -> [f64; 3] {
    QUARTERS[usize::from(x >= width / 2) + 2 * usize::from(y >= height / 2)]
}

pub(super) fn shown(subtype: GUID, tags: (u32, u32), data: Vec<u8>) -> Shown {
    Shown {
        subtype,
        size: SIZE,
        rate: 30,
        tags,
        stride: None,
        data,
    }
}

/// Picture in NV12, coded as `tags` says.
pub(super) fn nv12(size: (u32, u32), tags: (u32, u32)) -> Shown {
    let matrix = if tags.0 == 2 { BT601 } else { BT709 };
    let range = if tags.1 == 1 {
        ColorRange::Full
    } else {
        ColorRange::Limited
    };
    let at = |x, y| code(unit(quarter((x, y), size)), matrix, range);
    let rows = |step: usize| (0..size.1).step_by(step);
    let luma = rows(1).flat_map(|y| (0..size.0).map(move |x| at(x, y)[0]));
    let mut data: Vec<_> = luma.collect();
    for y in rows(2) {
        for x in (0..size.0).step_by(2) {
            data.extend_from_slice(&at(x, y)[1..]);
        }
    }
    Shown {
        size,
        ..shown(MFVideoFormat_NV12, tags, data)
    }
}

/// Picture in YUY2, limited range.
pub(super) fn yuy2(size: (u32, u32), tags: (u32, u32)) -> Shown {
    let matrix = if tags.0 == 2 { BT601 } else { BT709 };
    let mut data = Vec::new();
    for y in 0..size.1 {
        for x in (0..size.0).step_by(2) {
            let colour = unit(quarter((x, y), size));
            let [y, u, v] = code(colour, matrix, ColorRange::Limited);
            data.extend_from_slice(&[y, u, y, v]);
        }
    }
    Shown {
        size,
        ..shown(MFVideoFormat_YUY2, tags, data)
    }
}

/// Picture in BGRA, from its bottom row if `is_bottom_up`.
pub(super) fn bgra(size: (u32, u32), is_bottom_up: bool) -> Shown {
    let mut data = Vec::new();
    for row in 0..size.1 {
        let y = if is_bottom_up { size.1 - 1 - row } else { row };
        for x in 0..size.0 {
            let [r, g, b] = quarter((x, y), size).map(|value| value as u8);
            data.extend_from_slice(&[b, g, r, 255]);
        }
    }
    let stride = size.0 as i32 * 4;
    Shown {
        size,
        stride: Some(if is_bottom_up { -stride } else { stride }),
        ..shown(MFVideoFormat_RGB32, (0, 0), data)
    }
}

/// Values in the middle of each quarter of an image.
pub(super) fn middles(frame: &VideoFrame) -> [[u8; 3]; 4] {
    let (width, height) = (frame.size().width(), frame.size().height());
    [(1, 1), (3, 1), (1, 3), (3, 3)].map(|(x, y)| {
        let (x, y) = (
            (width / 4 * x) as usize & !1,
            (height / 4 * y) as usize & !1,
        );
        let chroma = y / 2 * width as usize + x;
        [
            frame.luma()[y * width as usize + x],
            frame.chroma()[chroma],
            frame.chroma()[chroma + 1],
        ]
    })
}

/// Picture in JPEG, by a camera that gives its images in `tags`.
pub(super) fn jpeg(tags: (u32, u32)) -> Shown {
    Shown {
        size: JPEG_SIZE,
        ..shown(MFVideoFormat_MJPG, tags, JPEG.to_vec())
    }
}

/// What [`middles`] reads of the picture in the coding of the chain.
pub(super) fn wanted(range: ColorRange) -> [[u8; 3]; 4] {
    QUARTERS.map(|colour| code(unit(colour), BT709, range))
}
