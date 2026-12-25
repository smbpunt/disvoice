//! Size of the places of the call view once webcams are seen in it (F478),
//! pure geometry: all the same, webcam or photo, as large as the room allows.
//! The interface lays them out in lines and scrolls when even the smallest do
//! not all fit.

/// Lengths of the interface, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GallerySizes {
    /// Room between two places.
    pub gap: f32,
    /// Height of what is under each picture: name, state.
    pub text: f32,
    /// Least width of a place, as long as the room has it.
    pub least: f32,
}

/// Shape of most webcams.
const WEBCAM: f32 = 16.0 / 9.0;

/// Width and height of each of `count` places in a room of `room` (width,
/// height) points: as many lines and columns as show the pictures the largest.
pub fn gallery_cell(room: (f32, f32), count: usize, sizes: GallerySizes) -> (f32, f32) {
    let width_in = |columns: usize| {
        let lines = count.div_ceil(columns);
        let share =
            |room: f32, places: usize| (room - sizes.gap * (places as f32 - 1.0)) / places as f32;
        share(room.0, columns).min((share(room.1, lines) - sizes.text) * WEBCAM)
    };
    let largest = (1..=count).map(width_in).fold(0.0, f32::max);
    // Whole points: a line must not break for a rounding.
    let width = largest.max(sizes.least).min(room.0.max(0.0)).floor();
    (width, width / WEBCAM + sizes.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: GallerySizes = GallerySizes {
        gap: 10.0,
        text: 40.0,
        least: 264.0,
    };

    /// Places in a line of this width, and lines they take.
    fn lines(room: f32, count: usize, cell: f32) -> usize {
        let columns = ((room + SIZES.gap) / (cell + SIZES.gap)).floor() as usize;
        count.div_ceil(columns.max(1))
    }

    /// F478: from 1 to 16 places, in a wide room as in a high one, they all fit
    /// without scrolling as long as they are larger than the least; more people
    /// never makes them larger.
    #[test]
    fn the_places_fill_the_room_and_all_fit() {
        for room in [(1400.0, 900.0), (900.0, 1400.0), (364.0, 500.0)] {
            let mut before = f32::INFINITY;
            for count in 1..=16 {
                let (width, height) = gallery_cell(room, count, SIZES);
                assert!(width <= before && width <= room.0, "{room:?} {count}");
                before = width;
                assert!((height - 40.0 - width * 9.0 / 16.0).abs() < 0.01);
                if width > SIZES.least {
                    let lines = lines(room.0, count, width) as f32;
                    let taken = lines * (height + SIZES.gap) - SIZES.gap;
                    assert!(taken <= room.1 + 0.01, "{room:?} {count}: {taken}");
                }
            }
        }
    }

    /// Alone, the whole width or the whole height; too many, the least width,
    /// or that of a narrower room.
    #[test]
    fn the_extremes() {
        assert_eq!(gallery_cell((800.0, 2000.0), 1, SIZES).0, 800.0);
        assert_eq!(gallery_cell((8000.0, 490.0), 1, SIZES), (800.0, 490.0));
        assert_eq!(gallery_cell((800.0, 600.0), 60, SIZES).0, 264.0);
        assert_eq!(gallery_cell((200.0, 600.0), 60, SIZES).0, 200.0);
        assert_eq!(gallery_cell((-5.0, 0.0), 0, SIZES).0, 0.0);
    }
}
