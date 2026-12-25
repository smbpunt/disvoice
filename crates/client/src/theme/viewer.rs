//! Dimensions of the watched videos in the call view and of their controls
//! (F263, F462), of the webcams at the place of the photos (F478)
//! and over the shares (F482). The same in light and dark.

use gpui::{Pixels, px};

/// Watched videos.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ViewerSizes {
    /// Least width left to the title of the share beside the labelled
    /// commands: below, the commands keep only their icon.
    pub(crate) title_min: Pixels,
    /// Width of the title before the row shares out its room: none, it
    /// takes what the rest leaves, and adds nothing to the row's least
    /// width.
    pub(crate) title_basis: Pixels,
    /// Least and greatest width of a small video.
    pub(crate) small_min: Pixels,
    pub(crate) small_max: Pixels,
    /// Width from which the name, the volume and the buttons of a video hold
    /// on one line; below, they are stacked.
    pub(crate) line_from: Pixels,
    /// Height from which a stacked video has room for its volume.
    pub(crate) volume_from: Pixels,
    /// Least width of the place of a participant once webcams are seen: a
    /// large photo fits in it.
    pub(crate) seat_min: Pixels,
    /// Height of the name and the state under a place, and of the line that
    /// says why a webcam is not seen.
    pub(crate) seat_text: Pixels,
    pub(crate) seat_note: Pixels,
    /// Width of a webcam in the small row, as high as the photos.
    pub(crate) seat_small: Pixels,
    /// Least and greatest width of a webcam over a share (F482).
    pub(crate) bubble_min: Pixels,
    pub(crate) bubble_max: Pixels,
}

impl ViewerSizes {
    pub(crate) fn new() -> Self {
        Self {
            title_min: px(160.),
            title_basis: px(0.),
            small_min: px(160.),
            small_max: px(280.),
            line_from: px(480.),
            volume_from: px(120.),
            seat_min: px(264.),
            seat_text: px(60.),
            seat_note: px(32.),
            seat_small: px(110.),
            bubble_min: px(96.),
            bubble_max: px(320.),
        }
    }
}
