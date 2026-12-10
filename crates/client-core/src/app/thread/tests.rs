use super::*;

fn id(value: u64) -> MessageId {
    MessageId::new(value).unwrap()
}

fn report(thread: &Thread, reading: Reading) -> ScrollReport {
    ScrollReport {
        serial: thread.order().map_or(0, |order| order.serial),
        reading,
    }
}

#[test]
fn a_jump_to_a_loaded_message_scrolls_and_highlights_it() {
    let mut thread = Thread::default();
    thread.show(id(5));
    assert_eq!(thread.focused(), Some(id(5)));
    assert_eq!(
        thread.order().map(|order| order.to),
        Some(ScrollTo::Message(id(5)))
    );
    assert!(!thread.sees_latest(WindowPlace::Latest));
}

#[test]
fn a_jump_waits_for_its_page_then_shows_the_target() {
    let mut thread = Thread::default();
    thread.show(id(5));
    thread.await_target(id(9));
    // During the wait, the old highlighting stays.
    assert_eq!(thread.focused(), Some(id(5)));
    assert_eq!(thread.awaiting(), Some(id(9)));
    thread.page_arrived(|loaded| loaded == id(4));
    assert_eq!(thread.awaiting(), Some(id(9)));
    thread.page_arrived(|loaded| loaded == id(9));
    assert_eq!(thread.focused(), Some(id(9)));
    assert_eq!(thread.awaiting(), None);
}

#[test]
fn a_refused_jump_leaves_the_thread_where_it_was() {
    let mut thread = Thread::default();
    thread.show(id(5));
    let order = thread.order();
    thread.await_target(id(9));
    thread.jump_failed(id(9));
    assert_eq!(thread.focused(), Some(id(5)));
    assert_eq!(thread.order(), order);
    // A refusal of an already replaced jump touches nothing.
    thread.await_target(id(11));
    thread.jump_failed(id(9));
    assert_eq!(thread.awaiting(), Some(id(11)));
}

#[test]
fn going_back_ends_the_highlight_and_asks_for_the_bottom() {
    let mut thread = Thread::default();
    thread.show(id(5));
    let before = thread.order().map(|order| order.serial);
    thread.back_to_latest();
    assert_eq!(thread.focused(), None);
    let order = thread.order().expect("scroll");
    assert_eq!(order.to, ScrollTo::Bottom);
    assert!(Some(order.serial) > before);
    assert!(thread.sees_latest(WindowPlace::Latest));
    assert!(!thread.sees_latest(WindowPlace::Detached));
}

/// The place comes from the interface: arrival at the bottom is said once, and
/// a report from before the last requested scroll does not count.
#[test]
fn only_reports_after_the_last_order_count() {
    let mut thread = Thread::default();
    thread.back_to_latest();
    let old = report(&thread, Reading::Above);
    assert!(!thread.scrolled(old));
    assert!(thread.scrolled(report(&thread, Reading::Bottom)));
    assert!(!thread.scrolled(report(&thread, Reading::Bottom)));
    thread.newer_requested(id(2));
    thread.newer_arrived(Some(id(3)));
    assert!(!thread.sees_latest(WindowPlace::Latest));
    // Stale report: ignored, even if it says the thread is at the bottom.
    assert!(!thread.scrolled(ScrollReport {
        reading: Reading::Bottom,
        ..old
    }));
    assert!(!thread.sees_latest(WindowPlace::Latest));
    // The message is too close to the bottom to go up: the thread stays there.
    assert!(thread.scrolled(report(&thread, Reading::Bottom)));
    assert!(thread.sees_latest(WindowPlace::Latest));
}

#[test]
fn a_newer_page_is_awaited_until_revealed_or_replaced() {
    let mut thread = Thread::default();
    thread.newer_requested(id(7));
    assert_eq!(thread.newer_from(), Some(id(7)));
    thread.newer_arrived(Some(id(8)));
    assert_eq!(thread.newer_from(), None);
    assert_eq!(
        thread.order().map(|order| order.to),
        Some(ScrollTo::Message(id(8)))
    );
    // Empty page: nothing moves.
    let order = thread.order();
    thread.newer_requested(id(8));
    thread.newer_arrived(None);
    assert_eq!((thread.newer_from(), thread.order()), (None, order));
    thread.newer_requested(id(9));
    thread.await_target(id(2));
    assert_eq!(thread.newer_from(), None);
}
