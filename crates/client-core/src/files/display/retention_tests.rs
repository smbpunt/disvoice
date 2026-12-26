use super::*;

/// The panels of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Panel {
    Thread,
    Column,
}

use Panel::{Column, Thread};

/// A cache whose values are numbers: what is released is collected.
fn cache() -> Retention<&'static str, u32, Panel> {
    Retention::default()
}

#[test]
fn an_entry_asked_for_by_each_frame_stays() {
    let mut cache = cache();
    cache.begin_frame(Thread);
    cache.insert("a", 1, Thread);
    for _ in 0..5 {
        assert!(cache.begin_frame(Thread).is_empty());
        assert_eq!(cache.touch(&"a", Thread).copied(), Some(1));
    }
    assert_eq!(cache.len(), 1);
    assert!(!cache.has_stale(Thread));
}

/// Scrolled out (no longer asked for): it stays the frame after, as a
/// neighbour, and leaves at the start of the following one.
#[test]
fn an_entry_no_frame_asks_for_leaves_after_one_frame() {
    let mut cache = cache();
    cache.begin_frame(Thread);
    cache.insert("a", 1, Thread);
    cache.insert("b", 2, Thread);
    cache.begin_frame(Thread);
    cache.touch(&"a", Thread);
    assert!(cache.has_stale(Thread), "b waits for one more frame");
    assert_eq!(cache.begin_frame(Thread), vec![2]);
    cache.touch(&"a", Thread);
    assert!(!cache.has_stale(Thread));
    assert_eq!(cache.len(), 1);
}

/// The thread left: no picture is asked for any more, everything leaves
/// all the same, at the panel's own frames.
#[test]
fn everything_leaves_when_nothing_is_asked_for() {
    let mut cache = cache();
    cache.begin_frame(Thread);
    for (key, value) in [("a", 1), ("b", 2), ("c", 3)] {
        cache.insert(key, value, Thread);
    }
    assert!(cache.begin_frame(Thread).is_empty());
    let mut released = cache.begin_frame(Thread);
    released.sort_unstable();
    assert_eq!(released, [1, 2, 3]);
    assert!(cache.is_empty());
    assert!(!cache.has_stale(Thread));
}

/// Each value is handed back exactly once, whether it was replaced,
/// retired, evicted, left by a panel or drained at the release of the window.
#[test]
fn each_value_is_released_exactly_once() {
    let mut cache = cache();
    let mut released = Vec::new();
    let keys = ["a", "b", "c", "d"];
    let mut next = 0;
    for frame in 0..40_usize {
        // One panel draws every frame, the other now and then.
        let panel = if frame % 4 == 3 { Column } else { Thread };
        released.extend(cache.begin_frame(panel));
        // A window of two keys that moves, as a scrolled thread does.
        for key in keys.iter().skip(frame % 3).take(2) {
            if cache.touch(key, panel).is_none() {
                next += 1;
                cache.insert(key, next, panel);
            }
        }
        // The animated entry changes its frame every other frame.
        if frame % 2 == 0 {
            next += 1;
            cache.insert("a", next, panel);
        }
        if frame % 5 == 0 {
            next += 1;
            cache.retire(next);
        }
        if frame % 13 == 12 {
            released.extend(cache.leave(Column));
        }
    }
    released.extend(cache.drain());
    released.sort_unstable();
    let expected: Vec<u32> = (1..=next).collect();
    assert_eq!(released, expected);
}

#[test]
fn a_retired_value_leaves_with_the_next_frame() {
    let mut cache = cache();
    cache.begin_frame(Thread);
    cache.insert("gif", 1, Thread);
    cache.retire(7);
    assert_eq!(cache.begin_frame(Thread), vec![7]);
    assert_eq!(cache.get_mut(&"gif").copied(), Some(1));
}

/// A panel that is not drawn again keeps what it shows, however often the
/// others are: GPUI replays its last draw.
#[test]
fn a_panel_keeps_its_pictures_while_another_is_drawn() {
    let mut cache = cache();
    cache.begin_frame(Thread);
    cache.insert("row", 1, Thread);
    cache.insert("avatar", 2, Thread);
    for _ in 0..100 {
        assert!(cache.begin_frame(Column).is_empty());
        cache.touch(&"avatar", Column);
        assert!(!cache.has_stale(Column) && !cache.has_stale(Thread));
    }
    assert_eq!(cache.get(&"row").copied(), Some(1));
    // The thread scrolled: what the column still shows stays.
    cache.begin_frame(Thread);
    assert_eq!(cache.begin_frame(Thread), vec![1]);
    assert_eq!(cache.holders(&"avatar").collect::<Vec<_>>(), [Column]);
    assert_eq!(cache.leave(Column), vec![2]);
}

/// A panel off the screen lets go of everything at once, and starts again
/// from nothing.
#[test]
fn a_panel_that_leaves_loses_everything() {
    let mut cache = cache();
    cache.begin_frame(Thread);
    cache.insert("both", 1, Thread);
    cache.begin_frame(Column);
    cache.touch(&"both", Column);
    cache.insert("own", 2, Column);
    assert_eq!(cache.leave(Column), vec![2]);
    assert!(cache.leave(Column).is_empty());
    assert_eq!(cache.leave(Thread), vec![1]);
    cache.begin_frame(Column);
    cache.insert("own", 3, Column);
    assert!(cache.begin_frame(Column).is_empty());
}
