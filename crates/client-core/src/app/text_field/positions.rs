//! Positions of a text field seen from outside: UTF-16 units of the
//! system input methods, and the dots drawn for a masked field.

use std::ops::Range;

use super::TextField;

impl TextField {
    /// UTF-8 range to UTF-16.
    pub fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        utf16_offset(&self.text, range.start)..utf16_offset(&self.text, range.end)
    }

    /// UTF-16 range to UTF-8.
    pub fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        utf8_offset(&self.text, range.start)..utf8_offset(&self.text, range.end)
    }

    /// Text to draw: each character of a masked field (password) becomes
    /// a dot.
    pub fn display_text(&self, masked: bool) -> String {
        if masked {
            MASK.to_string().repeat(self.text.chars().count())
        } else {
            self.text.clone()
        }
    }

    /// Position in the drawn text of a position in the content.
    pub fn to_display(&self, offset: usize, masked: bool) -> usize {
        if masked {
            self.text[..offset.min(self.text.len())].chars().count() * MASK.len_utf8()
        } else {
            offset
        }
    }

    /// Position in the content of a position in the drawn text.
    pub fn from_display(&self, offset: usize, masked: bool) -> usize {
        if !masked {
            return self.clamp(offset);
        }
        let chars = offset / MASK.len_utf8();
        self.text
            .char_indices()
            .nth(chars)
            .map_or(self.text.len(), |(index, _)| index)
    }
}

/// Character drawn in place of each character of a masked field.
const MASK: char = '\u{2022}';

/// UTF-8 offset of `offset` UTF-16 units.
pub(super) fn utf8_offset(text: &str, offset: usize) -> usize {
    let mut utf16 = 0;
    for (index, ch) in text.char_indices() {
        if utf16 >= offset {
            return index;
        }
        utf16 += ch.len_utf16();
    }
    text.len()
}

/// UTF-16 units before UTF-8 offset `offset`.
fn utf16_offset(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())]
        .chars()
        .map(char::len_utf16)
        .sum()
}
