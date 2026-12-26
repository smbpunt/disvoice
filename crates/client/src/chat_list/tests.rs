use disvoice_client_core::app::{
    CardTarget, MessageId, MessagePinView, Monogram, RichText, UserId,
};

use super::place::top_after;
use super::*;

fn message(id: u64, body: &str) -> MessageView {
    MessageView {
        id: MessageId::new(id).unwrap(),
        author: String::new(),
        author_monogram: Monogram::of(""),
        author_photo: None,
        author_card: CardTarget::for_interface_tests(UserId::new(1).unwrap()),
        time: String::new(),
        body: body.to_owned(),
        text: RichText::default(),
        note: None,
        mentions_me: false,
        quote: None,
        edited: false,
        own: false,
        bar: Vec::new(),
        menu: None,
        editing: false,
        focused: false,
        reactions: disvoice_client_core::app::ReactionsView::default(),
        pin: MessagePinView::default(),
        attachments: disvoice_client_core::app::AttachmentsView::default(),
        link_preview: None,
        seen: None,
        notices: Vec::new(),
    }
}

fn top(item: usize, offset: f32) -> Top {
    Top {
        item,
        offset: px(offset),
    }
}

/// Formatting toggle: all messages change, with an equal
/// count; the reading does not move.
#[test]
fn a_formatting_switch_keeps_the_reading_place() {
    let all = range(0, 20, 20);
    assert_eq!(top_after(top(6, 30.), 22, &all), Some(top(6, 30.)));
    assert_eq!(top_after(top(0, 12.), 22, &all), Some(top(0, 12.)));
}

/// The top message, half scrolled, is edited (or a spoiler is
/// revealed in it): it stays at the top, at the same offset.
#[test]
fn an_edited_top_message_keeps_the_reading_place() {
    // Message 2 = item 3.
    assert_eq!(
        top_after(top(3, 40.), 12, &range(2, 3, 3)),
        Some(top(3, 40.))
    );
    // A message higher up deleted: the reading moves up by one item.
    assert_eq!(
        top_after(top(5, 40.), 12, &range(1, 2, 1)),
        Some(top(4, 40.))
    );
    // The top message deleted: the next one takes its place.
    assert_eq!(
        top_after(top(3, 40.), 12, &range(2, 3, 2)),
        Some(top(3, 0.))
    );
}

/// At the bottom, the list follows the bottom: nothing to set again.
#[test]
fn at_the_bottom_the_list_stays_at_the_bottom() {
    assert_eq!(top_after(top(12, 0.), 12, &range(10, 10, 11)), None);
    assert_eq!(top_after(top(12, 0.), 12, &range(0, 10, 10)), None);
}

/// F32: an older page does not move what is being read, whether the
/// top is on a message or on the "Charger plus ancien" row.
#[test]
fn an_older_page_keeps_the_reading_place() {
    let older = range(0, 0, 50);
    assert_eq!(top_after(top(4, 25.), 12, &older), Some(top(54, 25.)));
    assert_eq!(top_after(top(0, 8.), 12, &older), Some(top(51, 0.)));
}

/// F32, F214: a newer page, added below what is being read, does not
/// move it.
#[test]
fn a_newer_page_keeps_the_reading_place() {
    assert_eq!(
        top_after(top(4, 25.), 12, &range(10, 10, 60)),
        Some(top(4, 25.))
    );
}

/// F35, F214: at the bottom, an arrived message makes the bottom followed; a
/// newer page does not move anything (the model places the thread on its start);
/// elsewhere, nothing moves.
#[test]
fn the_bottom_is_followed_only_for_arrived_messages() {
    // 10 messages, top and bottom rows: 12 items.
    let bottom = top(12, 0.);
    assert_eq!(
        next_top(bottom, 12, 13, &range(10, 10, 11), true),
        Some(top(13, 0.))
    );
    assert_eq!(next_top(bottom, 12, 62, &range(10, 10, 60), false), None);
    assert_eq!(next_top(bottom, 12, 12, &range(3, 4, 4), false), None);
    assert_eq!(
        next_top(top(4, 25.), 12, 62, &range(10, 10, 60), false),
        Some(top(4, 25.))
    );
}

/// F35, F214: the place of the thread is reported after each set scroll
/// or reset, even unchanged, then only when it changes;
/// never before a first requested scroll, to which it is tied.
#[test]
fn the_reading_is_reported_after_each_order_and_on_change() {
    let nothing = Reported::default();
    assert_eq!(decide(Reading::Bottom, nothing, Trigger::Frame(0)), None);
    // List with number 7, drawn as is.
    let applied = Reported {
        applied: Some(4),
        sent: Some(Reading::Bottom),
        generation: 7,
        drawn: 7,
    };
    let report = |reading| Some(ScrollReport { serial: 4, reading });
    assert_eq!(
        decide(Reading::Bottom, applied, Trigger::Frame(7)),
        report(Reading::Bottom)
    );
    assert_eq!(decide(Reading::Bottom, applied, Trigger::User), None);
    assert_eq!(
        decide(Reading::Above, applied, Trigger::User),
        report(Reading::Above)
    );
    let fresh = Reported {
        sent: None,
        ..applied
    };
    assert_eq!(
        decide(Reading::Bottom, fresh, Trigger::User),
        report(Reading::Bottom)
    );
}

/// F35, F214: the list changed after the draw that requested the report
/// (`around` page arrived, new order applied, items not yet
/// measured): neither this report nor a user scroll go out
/// with the new number; the next draw will report the real place.
#[test]
fn nothing_is_reported_from_an_undrawn_list() {
    // Draw of list 7; then replacement and order 5: list 9.
    let changed = Reported {
        applied: Some(5),
        sent: Some(Reading::Above),
        generation: 9,
        drawn: 7,
    };
    assert_eq!(decide(Reading::Bottom, changed, Trigger::Frame(7)), None);
    assert_eq!(decide(Reading::Bottom, changed, Trigger::User), None);
    // Drawn in turn: the next report goes out.
    let drawn = Reported {
        drawn: 9,
        ..changed
    };
    assert_eq!(
        decide(Reading::Bottom, drawn, Trigger::Frame(9)),
        Some(ScrollReport {
            serial: 5,
            reading: Reading::Bottom
        })
    );
}

fn range(start: usize, old_end: usize, new_end: usize) -> Changed {
    Changed {
        start,
        old_end,
        new_end,
    }
}

/// What changes between two threads drawn apart.
fn compared(old: &[MessageView], new: &[MessageView]) -> Changed {
    changed(&old.into(), &new.into())
}

/// The same messages given again by the model: nothing is remeasured, as
/// for equal ones drawn again.
#[test]
fn the_same_messages_given_again_replace_nothing() {
    for messages in [vec![], vec![message(1, "a"), message(2, "b")]] {
        let drawn: Arc<[MessageView]> = messages.into();
        let again: Arc<[MessageView]> = drawn.to_vec().into();
        let same = changed(&drawn, &Arc::clone(&drawn));
        assert!(same.is_empty());
        assert_eq!(same, changed(&drawn, &again));
    }
}

/// Received message, older page, edited message, deleted message:
/// only what changes is remeasured.
#[test]
fn only_changed_messages_are_replaced() {
    let base = [message(1, "a"), message(2, "b"), message(3, "c")];
    let mut appended = base.to_vec();
    appended.push(message(4, "d"));
    assert_eq!(compared(&base, &appended), range(3, 3, 4));
    let mut older = vec![message(9, "z")];
    older.extend(base.iter().cloned());
    assert_eq!(compared(&base, &older), range(0, 0, 1));
    let edited = [message(1, "a"), message(2, "B"), message(3, "c")];
    assert_eq!(compared(&base, &edited), range(1, 2, 2));
    let deleted = [message(1, "a"), message(3, "c")];
    assert_eq!(compared(&base, &deleted), range(1, 2, 1));
    assert!(compared(&base, &base).is_empty());
    assert!(compared(&[], &[]).is_empty());
}

/// F214: a requested scroll is applied once, to its message.
#[test]
fn a_scroll_order_points_at_its_message_once() {
    let shown = [message(4, "a"), message(7, "b"), message(9, "c")];
    let order = |serial, to| ScrollOrder { serial, to };
    let to = ScrollTo::Message(MessageId::new(7).unwrap());
    assert_eq!(target(&shown, order(3, to), Some(2)), Some(Target::Item(2)));
    assert_eq!(target(&shown, order(3, to), Some(3)), None);
    assert_eq!(
        target(&shown, order(4, ScrollTo::Bottom), Some(3)),
        Some(Target::Bottom)
    );
    let gone = ScrollTo::Message(MessageId::new(8).unwrap());
    assert_eq!(target(&shown, order(5, gone), Some(4)), None);
}

/// F391: a preview that joins a displayed message replaces that message
/// only, as an edit does; what is being read stays in place, above it, in
/// it or below it, and the bottom is followed only if it was.
#[test]
fn an_arriving_preview_keeps_the_reading_place() {
    use disvoice_client_core::app::{Intent, LinkPreviewView, PreviewCardView};
    let base: Vec<MessageView> = (1..=10).map(|id| message(id, "x")).collect();
    let mut with_preview = base.clone();
    with_preview[4].link_preview = Some(LinkPreviewView::Card(PreviewCardView {
        site: None,
        title: "Un titre".to_owned(),
        description: None,
        author: None,
        host: "exemple.fr".to_owned(),
        thumbnail: None,
        watch: None,
        open: Intent::Cancel,
        remove: None,
    }));
    let replaced = compared(&base, &with_preview);
    assert_eq!(replaced, range(4, 5, 5));
    // 10 messages, top and bottom rows: 12 items; message 5 = item 5.
    for reading in [top(2, 10.), top(5, 30.), top(8, 0.)] {
        assert_eq!(next_top(reading, 12, 12, &replaced, false), Some(reading));
    }
    assert_eq!(next_top(top(12, 0.), 12, 12, &replaced, false), None);
}
