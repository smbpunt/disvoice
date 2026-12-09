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
    // Pendant l'attente, l'ancienne mise en évidence reste.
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
    // Un refus d'un saut déjà remplacé ne touche à rien.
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
    let order = thread.order().expect("défilement");
    assert_eq!(order.to, ScrollTo::Bottom);
    assert!(Some(order.serial) > before);
    assert!(thread.sees_latest(WindowPlace::Latest));
    assert!(!thread.sees_latest(WindowPlace::Detached));
}

/// La place vient de l'interface : l'arrivée en bas est dite une fois, et
/// un rapport d'avant le dernier défilement demandé ne compte pas.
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
    // Rapport périmé : ignoré, même s'il dit le fil en bas.
    assert!(!thread.scrolled(ScrollReport {
        reading: Reading::Bottom,
        ..old
    }));
    assert!(!thread.sees_latest(WindowPlace::Latest));
    // Le message est trop près du bas pour monter : le fil y reste.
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
    // Page vide : rien ne bouge.
    let order = thread.order();
    thread.newer_requested(id(8));
    thread.newer_arrived(None);
    assert_eq!((thread.newer_from(), thread.order()), (None, order));
    thread.newer_requested(id(9));
    thread.await_target(id(2));
    assert_eq!(thread.newer_from(), None);
}
