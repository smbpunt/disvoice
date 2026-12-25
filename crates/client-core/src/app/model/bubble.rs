//! Webcam of someone over the screen they share (F482), pure geometry: a
//! bubble at the bottom right of the picture, that each one moves for
//! themselves. Its place is kept as a part of the room it can move in, so that
//! it stays inside the picture whatever the size at which the share is drawn:
//! tile, window of its own, fullscreen.

use super::mosaic::TileRect;

/// Where a bubble is in the room it can move in, in thousandths from the top
/// left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BubblePlace {
    across: u16,
    down: u16,
}

impl Default for BubblePlace {
    /// At the bottom right.
    fn default() -> Self {
        Self {
            across: WHOLE,
            down: WHOLE,
        }
    }
}

/// Lengths of the interface, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BubbleSizes {
    /// Room left between a bubble and the edge of the picture.
    pub margin: f32,
    /// Least width, as long as it hides little of the picture.
    pub least: f32,
    /// Greatest width.
    pub most: f32,
}

/// What a bubble moves in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BubbleRoom {
    /// Where the share is drawn (width, height), in points.
    pub room: (f32, f32),
    /// Size of its picture, in pixels, which keeps its proportions there;
    /// `None` until the first one comes: the whole room.
    pub picture: Option<(u32, u32)>,
    /// Lengths of the interface.
    pub sizes: BubbleSizes,
}

/// Both edges of the room, in thousandths.
const WHOLE: u16 = 1000;
/// Shape of most cameras.
const CAMERA: f32 = 16.0 / 9.0;
/// Part of the width of the picture a bubble takes.
const PART: f32 = 0.22;
/// Never more than this part of its width nor of its height.
const MOST: f32 = 0.5;

impl BubbleRoom {
    /// Rectangle of the bubble, from the top left corner of the room: always
    /// within the picture.
    pub fn rect(&self, place: BubblePlace) -> TileRect {
        let (first, free) = self.path();
        let along = |part: u16, free: f32| free * f32::from(part) / f32::from(WHOLE);
        TileRect {
            left: first.left + along(place.across, free.0),
            top: first.top + along(place.down, free.1),
            ..first
        }
    }

    /// Place of a bubble dragged until its top left corner is there; beyond an
    /// edge of the picture, it stays against it.
    pub fn place_at(&self, (left, top): (f32, f32)) -> BubblePlace {
        let (first, free) = self.path();
        let part = |moved: f32, free: f32| {
            if free > 0.0 {
                (moved / free * f32::from(WHOLE))
                    .round()
                    .clamp(0.0, f32::from(WHOLE)) as u16
            } else {
                WHOLE
            }
        };
        BubblePlace {
            across: part(left - first.left, free.0),
            down: part(top - first.top, free.1),
        }
    }

    /// The bubble at the top left, and how far it can go from there.
    fn path(&self) -> (TileRect, (f32, f32)) {
        let picture = self.drawn_picture();
        let width = (picture.width * PART)
            .max(self.sizes.least)
            .min(self.sizes.most)
            .min(picture.width * MOST)
            .min(picture.height * MOST * CAMERA);
        let height = width / CAMERA;
        let left = (picture.width - width, picture.height - height);
        let margin = self.sizes.margin.min(left.0 / 2.0).min(left.1 / 2.0);
        let first = TileRect {
            left: picture.left + margin,
            top: picture.top + margin,
            width,
            height,
        };
        (first, (left.0 - margin * 2.0, left.1 - margin * 2.0))
    }

    /// Where the picture is in the room, centred, as large as it can be.
    fn drawn_picture(&self) -> TileRect {
        let (width, height) = (self.room.0.max(0.0), self.room.1.max(0.0));
        let whole = TileRect {
            left: 0.0,
            top: 0.0,
            width,
            height,
        };
        let Some((across, down)) = self.picture.filter(|(w, h)| *w > 0 && *h > 0) else {
            return whole;
        };
        let (across, down) = (across as f32, down as f32);
        let scale = (width / across).min(height / down);
        let (drawn_width, drawn_height) = (across * scale, down * scale);
        TileRect {
            left: (width - drawn_width) / 2.0,
            top: (height - drawn_height) / 2.0,
            width: drawn_width,
            height: drawn_height,
        }
    }
}

#[cfg(test)]
mod tests;
