//! Displayed text of a message (F281, F282), as pure logic: each mention
//! span is replaced by `@` and the current nickname of the identity it
//! designates, from left to right, without reading the text of the span.
//! The thread, the excerpts (quoted message, pinned, results, home), the
//! copy and the start of an edit read the text through [`shown`], and
//! [`ServerState::shown_text`] is the entry kept for the bot; nothing
//! searches a nickname in the text.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::LazyLock;

use disvoice_protocol::{
    MentionSpan, MentionSpans, MessageContent, Nickname, QuotedContent, UserId,
};

use super::ServerState;

/// One `@nickname` of the displayed text.
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownMention {
    /// Bytes of the displayed text, `@` included.
    pub(crate) range: Range<usize>,
    /// Designated identity.
    pub(crate) user_id: UserId,
}

/// Displayed text of a message and the place of each of its spans.
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shown<'a> {
    /// The text as displayed; borrowed when there is no span.
    pub(crate) text: Cow<'a, str>,
    /// Spans, in text order, without overlap; the rank of a span here is
    /// its rank in [`placed`].
    pub(crate) mentions: Vec<ShownMention>,
}

#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
impl Shown<'_> {
    /// `@` and the current nickname of the span of rank `rank`.
    pub(crate) fn nickname(&self, rank: usize) -> Option<&str> {
        let mention = self.mentions.get(rank)?;
        self.text.get(mention.range.clone())
    }
}

/// Bytes of `body` covered by each span that fits, in order, with its
/// span: the only reading of the span positions, shared by the displayed
/// text and the source the thread parses. A span that does not fit or
/// overlaps the previous one is left out (the protocol already refuses
/// both).
pub(crate) fn placed<'s>(
    body: &str,
    spans: &'s MentionSpans,
) -> Vec<(Range<usize>, &'s MentionSpan)> {
    if spans.is_empty() {
        return Vec::new();
    }
    // Byte of each character, and of the end: spans count code points.
    let bounds: Vec<usize> = body
        .char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(body.len()))
        .collect();
    let byte = |position: u64| {
        usize::try_from(position)
            .ok()
            .and_then(|index| bounds.get(index).copied())
    };
    let mut out = Vec::with_capacity(spans.as_slice().len());
    let mut done = 0;
    for span in spans.as_slice() {
        let (Some(from), Some(to)) = (byte(span.start.get()), byte(span.end())) else {
            break;
        };
        if from >= done {
            out.push((from..to, span));
            done = to;
        }
    }
    out
}

/// Displayed text of `body`: the characters of each span become `@` and
/// the nickname `current` gives for its identity, or the nickname the
/// span carries.
pub(crate) fn shown<'a>(
    body: &'a str,
    spans: &'a MentionSpans,
    current: impl Fn(UserId) -> Option<&'a Nickname>,
) -> Shown<'a> {
    let places = placed(body, spans);
    if places.is_empty() {
        return Shown {
            text: Cow::Borrowed(body),
            mentions: Vec::new(),
        };
    }
    let mut text = String::with_capacity(body.len());
    let mut mentions = Vec::with_capacity(places.len());
    let mut done = 0;
    for (range, span) in places {
        text.push_str(&body[done..range.start]);
        let start = text.len();
        text.push('@');
        text.push_str(current(span.user_id).unwrap_or(&span.nickname).as_str());
        mentions.push(ShownMention {
            range: start..text.len(),
            user_id: span.user_id,
        });
        done = range.end;
    }
    text.push_str(&body[done..]);
    Shown {
        text: Cow::Owned(text),
        mentions,
    }
}

/// `shown` with the nickname of each span, after its `@`, through `mark`.
pub(crate) fn marked<'a>(shown: Shown<'a>, mark: impl Fn(&str) -> String) -> Cow<'a, str> {
    if shown.mentions.is_empty() {
        return shown.text;
    }
    let mut text = String::with_capacity(shown.text.len());
    let mut done = 0;
    for mention in &shown.mentions {
        // Each range starts on the `@` (one byte) and lies on character
        // boundaries of the displayed text.
        text.push_str(&shown.text[done..mention.range.start]);
        text.push('@');
        text.push_str(&mark(
            &shown.text[mention.range.start + 1..mention.range.end],
        ));
        done = mention.range.end;
    }
    text.push_str(&shown.text[done..]);
    Cow::Owned(text)
}

/// No span: the note of a playback mentions nobody.
pub(crate) static NO_SPANS: LazyLock<MentionSpans> = LazyLock::new(MentionSpans::default);

/// Text of a message and its mention spans, before [`shown`]. The note of a
/// playback has none: its sentence is written on screen, in the language of
/// each one, and its title is never read as a text of the chat (F539).
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) fn written(content: &MessageContent) -> (&str, &MentionSpans) {
    match content {
        MessageContent::Text(content) => (content.body_text(), content.mention_spans()),
        MessageContent::Playback(_) | MessageContent::Unknown => ("", &NO_SPANS),
    }
}

/// Same as [`written`], for the message quoted by a reply.
#[cfg_attr(
    not(feature = "share"),
    allow(dead_code, reason = "read by `app` (`share`)")
)]
pub(crate) fn written_quote(content: &QuotedContent) -> (&str, &MentionSpans) {
    match content {
        QuotedContent::Text(content) => (content.body_text(), content.mention_spans()),
        QuotedContent::Playback(_) | QuotedContent::Unknown => ("", &NO_SPANS),
    }
}

impl ServerState {
    /// Displayed text of a message or of a quoted message (F281): its
    /// `body` with each of its `spans` replaced by `@` and the current
    /// nickname, the latest this state holds (renamed during the session)
    /// or else the one the server joined to the span. This is the text to
    /// show, copy, edit or read aloud; `@all` and an `@nickname` without
    /// span stay as written.
    pub fn shown_text<'a>(&'a self, body: &'a str, spans: &'a MentionSpans) -> Cow<'a, str> {
        self.shown(body, spans).text
    }

    /// The displayed text of [`Self::shown_text`], in which the nickname
    /// of each span goes through `mark` after its `@`: for a reader that
    /// must tell a nickname from the text around it (the bot quotes it as
    /// data). Nothing else of the text changes.
    pub fn shown_text_marked<'a>(
        &'a self,
        body: &'a str,
        spans: &'a MentionSpans,
        mark: impl Fn(&str) -> String,
    ) -> Cow<'a, str> {
        marked(self.shown(body, spans), mark)
    }

    /// Displayed text and place of each span, for the screen.
    pub(crate) fn shown<'a>(&'a self, body: &'a str, spans: &'a MentionSpans) -> Shown<'a> {
        shown(body, spans, |user| self.renamed.get(user))
    }
}

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
