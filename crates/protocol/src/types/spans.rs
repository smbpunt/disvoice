//! Places of the `@nickname` of a message (F281, F282): the text keeps
//! what was written, the span says which identity it designates.

use serde::{Deserialize, Serialize};

use crate::constants::{MAX_MENTION_SPANS, MAX_MESSAGE_CHARS};
use crate::error::ValidationError;
use crate::types::bounded::{BoundedInt, RangeRule};
use crate::types::ids::UserId;
use crate::types::text::Nickname;

/// Rule for the start of a span: a character of a message, counted from 0.
#[derive(Debug)]
pub enum SpanStartRule {}
impl RangeRule for SpanStartRule {
    const FIELD: &'static str = "start";
    const MIN: u64 = 0;
    const MAX: u64 = MAX_MESSAGE_CHARS as u64 - 2;
}

/// First character of a span, in Unicode code points from the start of
/// the text.
pub type SpanStart = BoundedInt<SpanStartRule>;

/// Rule for the length of a span: `@` and at least one character.
#[derive(Debug)]
pub enum SpanLengthRule {}
impl RangeRule for SpanLengthRule {
    const FIELD: &'static str = "length";
    const MIN: u64 = 2;
    const MAX: u64 = MAX_MESSAGE_CHARS as u64;
}

/// Length of a span, in Unicode code points, `@` included.
pub type SpanLength = BoundedInt<SpanLengthRule>;

/// The `length` characters from character `start` of the text designate
/// `user_id`, whose current nickname is `nickname`. A span is a mention
/// only if `user_id` is in the mentions of the message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionSpan {
    /// First character, `@` included.
    pub start: SpanStart,
    /// Number of characters.
    pub length: SpanLength,
    /// Designated identity.
    pub user_id: UserId,
    /// Its current nickname, shown after `@` in place of the span.
    pub nickname: Nickname,
}

impl MentionSpan {
    /// Character following the span.
    pub fn end(&self) -> u64 {
        self.start.get() + self.length.get()
    }
}

/// Spans of a text: 0 to `MAX_MENTION_SPANS`, sorted by `start`, without
/// overlap. Whether they fit in the text is checked by the content that
/// carries them. In JSON: a list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<MentionSpan>", into = "Vec<MentionSpan>")]
pub struct MentionSpans(Vec<MentionSpan>);

impl MentionSpans {
    /// Validates and builds the list.
    pub fn new(spans: Vec<MentionSpan>) -> Result<Self, ValidationError> {
        if spans.len() > MAX_MENTION_SPANS {
            return Err(ValidationError::OutOfRange {
                field: "mention_spans",
                min: 0,
                max: MAX_MENTION_SPANS as u64,
                actual: spans.len() as u64,
            });
        }
        if spans
            .windows(2)
            .any(|pair| pair[0].end() > pair[1].start.get())
        {
            return Err(ValidationError::Inconsistent {
                field: "mention_spans",
            });
        }
        Ok(Self(spans))
    }

    /// Spans, by increasing `start`.
    pub fn as_slice(&self) -> &[MentionSpan] {
        &self.0
    }

    /// Is the list empty?
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Checks that every span fits in a text of `chars` characters (none
    /// without text).
    pub(crate) fn check_fit(&self, chars: usize) -> Result<(), ValidationError> {
        let end = self.0.last().map_or(0, MentionSpan::end);
        if end > chars as u64 {
            return Err(ValidationError::Inconsistent {
                field: "mention_spans",
            });
        }
        Ok(())
    }
}

impl TryFrom<Vec<MentionSpan>> for MentionSpans {
    type Error = ValidationError;
    fn try_from(spans: Vec<MentionSpan>) -> Result<Self, Self::Error> {
        Self::new(spans)
    }
}

impl From<MentionSpans> for Vec<MentionSpan> {
    fn from(spans: MentionSpans) -> Self {
        spans.0
    }
}
