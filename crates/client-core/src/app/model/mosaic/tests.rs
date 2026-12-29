//! Places of the videos in the call view (F459, F462, F481), in every window
//! from the narrowest to a wide one.

use super::*;

/// Height of the row of the webcams.
const ROW: f32 = 80.0;

/// The lengths the interface gives.
const SIZES: MosaicSizes = MosaicSizes {
    row: Some(ROW),
    gap: 8.0,
    small_min: 160.0,
    small_max: 280.0,
};

/// Rooms of the call view: a wide window, an ordinary one, the narrowest and
/// a tall one.
const ROOMS: [(f32, f32); 5] = [
    (1900.0, 900.0),
    (900.0, 650.0),
    (380.0, 420.0),
    (380.0, 1200.0),
    (1200.0, 300.0),
];

/// Tolerance of the sums of `f32`.
const ROUNDING: f32 = 0.01;

fn shape(shares: usize, large: Option<usize>, mine: bool) -> MosaicShape {
    MosaicShape {
        shares,
        large,
        mine,
    }
}

fn placed(room: (f32, f32), shape: MosaicShape) -> MosaicLayout {
    mosaic_layout(room, shape, SIZES)
}

/// Every shape of 0 to 3 shares, each large or none, with and without mine.
fn shapes() -> Vec<MosaicShape> {
    let mut all = Vec::new();
    for shares in 0..=3 {
        for mine in [false, true] {
            all.push(shape(shares, None, mine));
            all.extend((0..shares).map(|large| shape(shares, Some(large), mine)));
        }
    }
    all
}

fn same_size(a: &TileRect, b: &TileRect) -> bool {
    (a.width - b.width).abs() < ROUNDING && (a.height - b.height).abs() < ROUNDING
}

fn apart(a: &TileRect, b: &TileRect) -> bool {
    a.left + a.width <= b.left + ROUNDING
        || b.left + b.width <= a.left + ROUNDING
        || a.top + a.height <= b.top + ROUNDING
        || b.top + b.height <= a.top + ROUNDING
}

/// Every tile asked for is there, inside the room, over no other nor over
/// the row, and none is empty.
#[test]
fn no_tile_overlaps_another_or_leaves_the_room() {
    for room in ROOMS {
        for shape in shapes() {
            let layout = placed(room, shape);
            assert_eq!(layout.shares.len(), shape.shares, "{shape:?}");
            assert_eq!(layout.mine.is_some(), shape.mine, "{shape:?}");
            let mut all = Vec::from_iter(layout.row);
            all.extend(&layout.shares);
            all.extend(layout.mine);
            for (rank, tile) in all.iter().enumerate() {
                let case = format!("{room:?} {shape:?} {tile:?}");
                assert!(tile.width > 0.0 && tile.height > 0.0, "{case}");
                assert!(tile.left >= -ROUNDING && tile.top >= -ROUNDING, "{case}");
                assert!(tile.left + tile.width <= room.0 + ROUNDING, "{case}");
                assert!(tile.top + tile.height <= room.1 + ROUNDING, "{case}");
                for other in &all[rank + 1..] {
                    assert!(apart(tile, other), "{case} over {other:?}");
                }
            }
        }
    }
}

/// F462: alone, a share takes all the room under the row, large or not.
#[test]
fn a_single_share_takes_everything() {
    for room in ROOMS {
        for large in [None, Some(0)] {
            let [only] = placed(room, shape(1, large, false)).shares[..] else {
                panic!("one tile");
            };
            let top = ROW + SIZES.gap;
            assert_eq!(only, TileRect::new(0.0, top, room.0, room.1 - top));
        }
    }
}

/// F462: in the grid, the shares all have the same size, mine or not.
#[test]
fn the_grid_gives_the_same_size_to_all() {
    for room in ROOMS {
        for shares in [2, 3] {
            for mine in [false, true] {
                let layout = placed(room, shape(shares, None, mine));
                let first = &layout.shares[0];
                let same = layout.shares.iter().all(|tile| same_size(tile, first));
                assert!(same, "{room:?} {layout:?}");
            }
        }
    }
}

/// F462: the large one is larger than each other one; the others, mine
/// included, are small and alike, in the order they were added.
#[test]
fn one_large_and_the_others_small() {
    for room in ROOMS {
        for (shares, large) in [(2, 0), (2, 1), (3, 0), (3, 1), (3, 2)] {
            let layout = placed(room, shape(shares, Some(large), true));
            let big = layout.shares[large];
            let mut small = layout.shares.clone();
            small.remove(large);
            small.extend(layout.mine);
            for tile in &small {
                let picture = |tile: &TileRect| tile.width.min(tile.height * SCREEN);
                assert!(picture(&big) > 1.5 * picture(tile), "{room:?} {layout:?}");
                assert!(same_size(tile, &small[0]));
            }
            let order = |a: &TileRect, b: &TileRect| a.top < b.top || a.left < b.left;
            assert!(small.windows(2).all(|pair| order(&pair[0], &pair[1])));
        }
    }
}

/// F459: mine is small beside the others and does not count among them: a
/// single watched share stays the large one, two keep the same size.
#[test]
fn my_share_is_small_beside_the_others() {
    for room in ROOMS {
        for shares in 1..=3 {
            let layout = placed(room, shape(shares, None, true));
            let mine = layout.mine.expect("my share");
            assert!(mine.width <= SIZES.small_max);
            let area = |tile: &TileRect| tile.width * tile.height;
            let larger = layout.shares.iter().all(|tile| area(tile) > area(&mine));
            assert!(larger, "{room:?} {layout:?}");
        }
    }
}

/// F459: when I watch none, mine takes the place.
#[test]
fn my_share_alone_takes_the_place() {
    for room in ROOMS {
        let mine = placed(room, shape(0, None, true)).mine;
        assert_eq!(mine, placed(room, shape(1, None, false)).shares.pop());
    }
}

/// Small tiles keep the shape of a screen, whatever the room.
#[test]
fn small_tiles_have_the_shape_of_a_screen() {
    for room in ROOMS {
        let layout = placed(room, shape(3, Some(1), true));
        for tile in [layout.shares[0], layout.shares[2], layout.mine.unwrap()] {
            assert!((tile.width / tile.height - SCREEN).abs() < ROUNDING);
        }
    }
}

/// A narrow window: the grid stacks its shares, and the small ones go under
/// the large one; in a wide one, side by side.
#[test]
fn a_narrow_room_stacks_what_a_wide_one_puts_side_by_side() {
    let (wide, narrow) = ((1900.0, 900.0), (380.0, 820.0));
    let two = |room| placed(room, shape(2, None, false)).shares;
    assert_eq!(two(wide)[0].top, two(wide)[1].top);
    assert_eq!(two(narrow)[0].left, two(narrow)[1].left);
    assert_eq!(two(narrow)[0].width, narrow.0);
    let large = |room| placed(room, shape(2, Some(0), false)).shares;
    assert!(large(wide)[1].left > large(wide)[0].left + large(wide)[0].width);
    assert!(large(narrow)[1].top > large(narrow)[0].top + large(narrow)[0].height);
}

/// F481: the row keeps its height at the top, over the whole width. In a room
/// it fills alone, the tiles are empty, not negative.
#[test]
fn the_row_stays_at_the_top() {
    for shape in shapes() {
        let layout = placed((900.0, 650.0), shape);
        assert_eq!(layout.row, Some(TileRect::new(0.0, 0.0, 900.0, ROW)));
    }
    let tiny = placed((50.0, 40.0), shape(3, Some(0), true));
    assert_eq!(tiny.row.map(|row| row.height), Some(40.0));
    for tile in tiny.shares.iter().chain(&tiny.mine) {
        assert_eq!((tile.width.max(0.0), tile.height), (tile.width, 0.0));
    }
}

/// F481: without a webcam, neither the row nor the gap under it: the tiles have
/// the whole room.
#[test]
fn without_a_webcam_the_tiles_have_the_whole_room() {
    let sizes = MosaicSizes { row: None, ..SIZES };
    for (width, height) in ROOMS {
        for shape in shapes() {
            let layout = mosaic_layout((width, height), shape, sizes);
            assert_eq!(layout.row, None);
            let room = TileRect::new(0.0, 0.0, width, height);
            let tiles = mosaic_tiles(room, shape, sizes);
            assert_eq!((layout.shares, layout.mine), tiles);
        }
        let alone = mosaic_layout((width, height), shape(1, None, false), sizes);
        assert_eq!(alone.shares, [TileRect::new(0.0, 0.0, width, height)]);
    }
}
