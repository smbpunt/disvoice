//! Source parsed for a message (F281), in the thread as in the excerpts:
//! its text as written, each span replaced by one marker character that
//! names its rank. The parsing (`crates/text`) then keeps each span whole
//! and in place, whatever the nickname holds: a nickname is never
//! formatted and never formats its neighbours. The screen puts back the
//! `@nickname` of the rank ([`restore`]), taken from the displayed text
//! ([`Shown::nickname`]), without searching any nickname in the text. The
//! source holds no nickname: a rename parses nothing again.

use std::borrow::Cow;

use disvoice_protocol::{MAX_MENTION_SPANS, MentionSpans};

use crate::state::shown::{Shown, placed};

/// Marker of the span of rank 0; the following ranks follow it, in the
/// Supplementary Private Use Area-A, never drawn.
const FIRST_MARKER: u32 = 0xF_0000;

/// Rank of the span a character marks, if it is a marker.
pub(crate) fn marker_rank(character: char) -> Option<usize> {
    let rank = u32::from(character).checked_sub(FIRST_MARKER)?;
    let rank = usize::try_from(rank).ok()?;
    (rank < MAX_MENTION_SPANS).then_some(rank)
}

/// Marker of the span of rank `rank` (below `MAX_MENTION_SPANS`).
fn marker(rank: usize) -> char {
    u32::try_from(rank)
        .ok()
        .and_then(|rank| char::from_u32(FIRST_MARKER + rank))
        .unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Source of `body`: its spans become their markers, by the same
/// placement as the displayed text ([`placed`]), so a rank here is the
/// rank of the same span in [`Shown`]. A marker already written in the
/// text (a character nobody types) becomes U+FFFD so that it designates
/// nobody. Borrowed when there is nothing to replace.
pub(crate) fn marked<'a>(body: &'a str, spans: &MentionSpans) -> Cow<'a, str> {
    let places = placed(body, spans);
    if places.is_empty() && !body.chars().any(|c| marker_rank(c).is_some()) {
        return Cow::Borrowed(body);
    }
    let mut source = String::with_capacity(body.len());
    let mut done = 0;
    for (rank, (range, _)) in places.into_iter().enumerate() {
        stray(&body[done..range.start], &mut source);
        source.push(marker(rank));
        done = range.end;
    }
    stray(&body[done..], &mut source);
    Cow::Owned(source)
}

/// Copies `part`, a typed marker turned into U+FFFD.
fn stray(part: &str, source: &mut String) {
    source.extend(part.chars().map(|character| match marker_rank(character) {
        Some(_) => char::REPLACEMENT_CHARACTER,
        None => character,
    }));
}

/// Text of a parsed piece with each marker replaced by the `@nickname` of
/// its rank in `shown`, as plain text (code, link, excerpt, hidden
/// spoiler). A marker of no span of `shown` is dropped.
pub(crate) fn restore<'t>(text: &'t str, shown: &Shown<'_>) -> Cow<'t, str> {
    if !text.chars().any(|c| marker_rank(c).is_some()) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match marker_rank(character) {
            Some(rank) => out.push_str(shown.nickname(rank).unwrap_or_default()),
            None => out.push(character),
        }
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests;
