//! Rules of the selection without a thread: heights, speed, hidden parts.
//! What is selected and copied of real messages is tested with the model
//! (`model/tests/selection.rs`).

use super::*;

/// F560: between two texts, or beyond the first and the last, the nearest
/// one is taken, and is told apart from a text really at this height.
#[test]
fn the_nearest_text_is_taken_at_a_height() {
    let texts = [(10.0, 30.0), (50.0, 90.0)];
    assert_eq!(text_at_height(&texts, 20.0), Some((0, true)));
    assert_eq!(text_at_height(&texts, 38.0), Some((0, false)));
    assert_eq!(text_at_height(&texts, 45.0), Some((1, false)));
    assert_eq!(text_at_height(&texts, 90.0), Some((1, true)));
    assert_eq!(text_at_height(&texts, -5.0), Some((0, false)));
    assert_eq!(text_at_height(&texts, 900.0), Some((1, false)));
    assert_eq!(text_at_height(&[], 20.0), None);
}

/// F560: beyond an edge, the thread scrolls that way, faster further away,
/// within bounds; not at all between the edges.
#[test]
fn the_thread_scrolls_only_beyond_its_edges() {
    let speed = |y| scroll_speed(y, 100.0, 500.0);
    for inside in [100.0, 300.0, 500.0] {
        assert_eq!(speed(inside), 0.0);
    }
    assert!(speed(99.0) < 0.0 && speed(501.0) > 0.0);
    assert!(speed(60.0) < speed(90.0) && speed(540.0) > speed(510.0));
    assert_eq!(speed(-9000.0), speed(-5000.0));
    assert_eq!(speed(9000.0), -speed(-9000.0));
}

/// F560: a hidden part is taken out wherever it falls in the range.
#[test]
fn hidden_parts_are_taken_out_of_a_range() {
    let hidden = [4..8, 12..16];
    for (range, left) in [
        (0..20, &[(0, 4), (8, 12), (16, 20)][..]),
        (5..7, &[]),
        (4..8, &[]),
        (6..14, &[(8, 12)]),
        (8..12, &[(8, 12)]),
        (0..3, &[(0, 3)]),
        (16..20, &[(16, 20)]),
        (7..7, &[]),
    ] {
        let kept = without_hidden(range.clone(), &hidden);
        let kept: Vec<(usize, usize)> = kept.iter().map(|r| (r.start, r.end)).collect();
        assert_eq!(kept, left, "{range:?}");
    }
    assert!(matches!(&without_hidden(2..9, &[])[..], [all] if *all == (2..9)));
}
