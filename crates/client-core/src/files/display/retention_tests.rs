use super::*;

/// A cache whose values are numbers: what is released is collected.
fn cache() -> Retention<&'static str, u32> {
    Retention::default()
}

#[test]
fn an_entry_asked_for_by_each_frame_stays() {
    let mut cache = cache();
    cache.begin_frame();
    cache.insert("a", 1);
    for _ in 0..5 {
        assert!(cache.begin_frame().is_empty());
        assert_eq!(cache.touch(&"a").copied(), Some(1));
    }
    assert_eq!(cache.len(), 1);
    assert!(!cache.has_stale());
}

/// Scrolled out (no longer asked for): it stays the frame after, as a
/// neighbour, and leaves at the start of the following one.
#[test]
fn an_entry_no_frame_asks_for_leaves_after_one_frame() {
    let mut cache = cache();
    cache.begin_frame();
    cache.insert("a", 1);
    cache.insert("b", 2);
    cache.begin_frame();
    cache.touch(&"a");
    assert!(cache.has_stale(), "b waits for one more frame");
    assert_eq!(cache.begin_frame(), vec![2]);
    cache.touch(&"a");
    assert!(!cache.has_stale());
    assert_eq!(cache.len(), 1);
}

/// The thread left: no picture is asked for any more, everything leaves
/// all the same, at the views' own frames.
#[test]
fn everything_leaves_when_nothing_is_asked_for() {
    let mut cache = cache();
    cache.begin_frame();
    for (key, value) in [("a", 1), ("b", 2), ("c", 3)] {
        cache.insert(key, value);
    }
    assert!(cache.begin_frame().is_empty());
    let mut released = cache.begin_frame();
    released.sort_unstable();
    assert_eq!(released, [1, 2, 3]);
    assert!(cache.is_empty());
    assert!(!cache.has_stale());
}

/// Each value is handed back exactly once, whether it was replaced,
/// retired, evicted or drained at the release of the view.
#[test]
fn each_value_is_released_exactly_once() {
    let mut cache = cache();
    let mut released = Vec::new();
    let keys = ["a", "b", "c", "d"];
    let mut next = 0;
    for frame in 0..40_usize {
        released.extend(cache.begin_frame());
        // A window of two keys that moves, as a scrolled thread does.
        for key in keys.iter().skip(frame % 3).take(2) {
            if cache.touch(key).is_none() {
                next += 1;
                cache.insert(key, next);
            }
        }
        // The animated entry changes its frame every other frame.
        if frame % 2 == 0 {
            next += 1;
            cache.insert("a", next);
        }
        if frame % 5 == 0 {
            next += 1;
            cache.retire(next);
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
    cache.begin_frame();
    cache.insert("gif", 1);
    cache.retire(7);
    assert!(cache.has_stale());
    assert_eq!(cache.begin_frame(), vec![7]);
    assert_eq!(cache.get_mut(&"gif").copied(), Some(1));
}

/// A page covers the thread: the pictures of its last frame stay as long
/// as it does, those of the page leave as ever.
#[test]
fn a_covered_thread_keeps_what_its_last_frame_asked_for() {
    let mut cache = cache();
    cache.begin_frame();
    cache.insert("gone", 1);
    cache.insert("row", 2);
    cache.insert("avatar", 3);
    cache.begin_frame();
    cache.touch(&"row");
    cache.touch(&"avatar");
    // Scrolled out just before: not held.
    assert_eq!(cache.begin_covered_frame(), vec![1]);
    cache.insert("page", 4);
    cache.touch(&"avatar");
    assert!(!cache.has_stale(), "no draw asked for what is held");
    assert!(cache.begin_covered_frame().is_empty());
    assert!(cache.has_stale(), "the page left its picture");
    assert_eq!(cache.begin_covered_frame(), vec![4]);
    for _ in 0..5 {
        assert!(cache.begin_covered_frame().is_empty());
        assert!(!cache.has_stale());
    }
    // Uncovered: the first frame finds everything, then the rule is back.
    assert!(cache.begin_frame().is_empty());
    assert_eq!(cache.touch(&"row").copied(), Some(2));
    assert!(cache.has_stale(), "the avatar was not asked for");
    assert_eq!(cache.begin_frame(), vec![3]);
    assert_eq!(cache.len(), 1);
}

/// The frame of a GIF replaced under the page leaves at once.
#[test]
fn a_value_retired_under_the_page_leaves() {
    let mut cache = cache();
    cache.begin_frame();
    cache.insert("gif", 1);
    cache.begin_covered_frame();
    cache.retire(7);
    assert!(cache.has_stale());
    assert_eq!(cache.begin_covered_frame(), vec![7]);
    assert_eq!(cache.get(&"gif").copied(), Some(1));
}
