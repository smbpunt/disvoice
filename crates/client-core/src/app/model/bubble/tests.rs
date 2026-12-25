//! Tests of the place of a bubble.

use super::*;

const SIZES: BubbleSizes = BubbleSizes {
    margin: 12.0,
    least: 96.0,
    most: 320.0,
};

fn room(room: (f32, f32), picture: Option<(u32, u32)>) -> BubbleRoom {
    BubbleRoom {
        room,
        picture,
        sizes: SIZES,
    }
}

/// Edges of the picture in each room: left, top, right, bottom.
fn rooms() -> Vec<(BubbleRoom, [f32; 4])> {
    vec![
        // The picture fills its room.
        (
            room((1600.0, 900.0), Some((1920, 1080))),
            [0.0, 0.0, 1600.0, 900.0],
        ),
        // Bands above and below, then on the sides.
        (
            room((1600.0, 1200.0), Some((1920, 1080))),
            [0.0, 150.0, 1600.0, 1050.0],
        ),
        (
            room((1000.0, 500.0), Some((500, 1000))),
            [375.0, 0.0, 625.0, 500.0],
        ),
        // Small tile; tiny ones; nothing drawn yet.
        (
            room((160.0, 90.0), Some((1280, 720))),
            [0.0, 0.0, 160.0, 90.0],
        ),
        (room((16.0, 9.0), Some((1280, 720))), [0.0, 0.0, 16.0, 9.0]),
        (room((800.0, 300.0), None), [0.0, 0.0, 800.0, 300.0]),
        (room((0.0, 0.0), Some((1280, 720))), [0.0; 4]),
    ]
}

/// F482: wherever it is dragged, even far outside, the bubble stays whole
/// inside the picture, not only inside the room, and never hides half of it.
#[test]
fn the_bubble_never_leaves_the_picture() {
    let far = [-1e6, -50.0, 0.0, 77.0, 400.0, 1e6, f32::INFINITY, f32::NAN];
    for (room, [left, top, right, bottom]) in rooms() {
        for x in far {
            for y in far {
                let at = room.rect(room.place_at((x, y)));
                let inside = at.left >= left - 0.01
                    && at.top >= top - 0.01
                    && at.left + at.width <= right + 0.01
                    && at.top + at.height <= bottom + 0.01;
                assert!(inside, "{room:?} {x} {y}: {at:?}");
                assert!(at.width <= (right - left) / 2.0 + 0.01, "{at:?}");
                assert!(at.height <= (bottom - top) / 2.0 + 0.01, "{at:?}");
            }
        }
    }
}

/// F482: without a move, at the bottom right of the picture.
#[test]
fn the_bubble_starts_at_the_bottom_right() {
    let (room, [.., right, bottom]) = rooms()[1];
    let at = room.rect(BubblePlace::default());
    assert!((at.left + at.width + SIZES.margin - right).abs() < 0.01);
    assert!((at.top + at.height + SIZES.margin - bottom).abs() < 0.01);
    assert_eq!((at.width, at.height), (320.0, 180.0));
}

/// Dropped where it is dragged, to the thousandth of the room.
#[test]
fn the_bubble_follows_the_pointer() {
    let (room, _) = rooms()[1];
    let at = room.rect(room.place_at((500.0, 400.0)));
    assert!((at.left - 500.0).abs() < 1.0 && (at.top - 400.0).abs() < 1.0);
}

/// F482: one place, whatever the size: the same corner of a small tile and of
/// a fullscreen.
#[test]
fn the_same_place_at_every_size() {
    let all = rooms();
    let place = all[0].0.place_at((-10.0, 5000.0));
    for (room, [left, _, right, bottom]) in &all {
        let at = room.rect(place);
        assert!(at.left - left <= SIZES.margin + 0.01);
        assert!(bottom - at.top - at.height <= SIZES.margin + 0.01);
        assert!(at.left <= (left + right) / 2.0);
    }
}
