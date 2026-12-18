//! Spans for the tests of the displayed text and of what draws it.

use disvoice_protocol::{MentionSpan, MentionSpans, Nickname, SpanLength, SpanStart, UserId};

/// User of identifier `value`.
pub(crate) fn user(value: u64) -> UserId {
    UserId::new(value).unwrap()
}

/// Span of `length` characters from character `start`, designating
/// `who`, whose nickname joined by the server is `name`.
pub(crate) fn span(start: u64, length: u64, who: u64, name: &str) -> MentionSpan {
    MentionSpan {
        start: SpanStart::new(start).unwrap(),
        length: SpanLength::new(length).unwrap(),
        user_id: user(who),
        nickname: Nickname::new(name).unwrap(),
    }
}

/// Valid list of spans.
pub(crate) fn spans(list: Vec<MentionSpan>) -> MentionSpans {
    MentionSpans::new(list).unwrap()
}
