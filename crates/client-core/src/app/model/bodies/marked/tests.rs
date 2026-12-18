//! Parsed source of a message and `@nickname` put back (F281).

use disvoice_protocol::MentionSpans;

use super::*;
use crate::state::shown::fixtures::{span, spans};
use crate::state::shown::shown;

/// Each span becomes the marker of its rank; the text around stays.
#[test]
fn spans_become_their_markers() {
    let spans = spans(vec![span(2, 4, 2, "bob"), span(12, 4, 3, "eve")]);
    let source = marked("**@bob** et @Ève", &spans);
    let ranks: Vec<Option<usize>> = source.chars().map(marker_rank).collect();
    assert_eq!(source.chars().count(), 10);
    assert_eq!(ranks[2], Some(0));
    assert_eq!(ranks[9], Some(1));
    assert_eq!(ranks.iter().flatten().count(), 2);
}

/// Without span, the text is borrowed; a marker typed in the text
/// designates nobody.
#[test]
fn a_typed_marker_designates_nobody() {
    let none = MentionSpans::default();
    assert!(matches!(marked("salut", &none), Cow::Borrowed("salut")));
    let typed = format!("a{}b", marker(0));
    assert_eq!(marked(&typed, &none), "a\u{FFFD}b");
    assert_eq!(marker_rank('@'), None);
    assert_eq!(marker_rank(marker(MAX_MENTION_SPANS - 1)), Some(99));
    assert_eq!(marker_rank(marker(MAX_MENTION_SPANS)), None);
}

/// The markers of a piece become the `@nickname` of their rank in the
/// displayed text; a text without marker is borrowed.
#[test]
fn restore_puts_back_the_displayed_nicknames() {
    let spans = spans(vec![span(0, 4, 2, "*bo*"), span(5, 4, 3, "eve")]);
    let displayed = shown("@bob @eve", &spans, |_| None);
    let piece = format!("`{} x {}`", marker(0), marker(1));
    assert_eq!(restore(&piece, &displayed), "`@*bo* x @eve`");
    assert!(matches!(restore("rien", &displayed), Cow::Borrowed("rien")));
    // A rank the message does not have is dropped.
    assert_eq!(restore(&format!("a{}b", marker(7)), &displayed), "ab");
}
