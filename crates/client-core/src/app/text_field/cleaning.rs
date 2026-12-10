//! What a text field accepts: one line or several, and its limit in
//! characters.

use std::borrow::Cow;

use unicode_segmentation::UnicodeSegmentation;

use super::{Lines, TextField};

impl TextField {
    /// `text` cleaned and cut to replace the whole content.
    pub(super) fn fitted(&self, text: &str) -> String {
        let current = self.text.chars().count();
        self.fit(&self.clean(text), current).to_owned()
    }

    /// Text as the field takes it, typed as well as composed.
    pub(super) fn clean<'a>(&self, text: &'a str) -> Cow<'a, str> {
        match self.lines {
            Lines::Single => Cow::Owned(single_line(text)),
            Lines::Multiple => multiline(text),
        }
    }

    /// Start of `text` that fits in the limit, `removed` characters of the
    /// current content being due to go.
    pub(super) fn fit<'a>(&self, text: &'a str, removed: usize) -> &'a str {
        let Some(max) = self.max_chars else {
            return text;
        };
        let room = (max + removed).saturating_sub(self.text.chars().count());
        let (mut end, mut used) = (0, 0);
        for grapheme in text.graphemes(true) {
            let chars = grapheme.chars().count();
            if used + chars > room {
                break;
            }
            used += chars;
            end += grapheme.len();
        }
        &text[..end]
    }
}

/// The field holds one line: pasted line breaks become spaces.
fn single_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// The field holds several lines (F197): `\r\n` and `\r` become `\n`, and
/// other control characters, tab aside, are dropped (the server would
/// refuse the message).
pub(crate) fn multiline(text: &str) -> Cow<'_, str> {
    let kept = |c: char| !c.is_control() || matches!(c, '\n' | '\t');
    if text.chars().all(kept) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .filter(|c| kept(*c))
            .collect(),
    )
}
