//! Units of a text that the cursor moves, selects and erases by (F225):
//! words, cut along Unicode word boundaries (UAX #29), and written lines.
//! Pure functions over byte offsets; every result falls on a grapheme
//! boundary.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// Start of the word before `at`, blanks and punctuation skipped first;
/// the start of the text if there is none.
pub(crate) fn previous_word_start(text: &str, at: usize) -> usize {
    text.split_word_bound_indices()
        .take_while(|(start, _)| *start < at)
        .filter(|(_, segment)| is_word(segment))
        .last()
        .map_or(0, |(start, _)| start)
}

/// End of the word after `at`, blanks and punctuation skipped first; the
/// end of the text if there is none.
pub(crate) fn next_word_end(text: &str, at: usize) -> usize {
    text.split_word_bound_indices()
        .map(|(start, segment)| (start + segment.len(), segment))
        .find(|(end, segment)| *end > at && is_word(segment))
        .map_or(text.len(), |(end, _)| end)
}

/// Start of the word after `at`, the rest of the current word and the
/// blanks and punctuation after it skipped (Ctrl+→ on Windows); the end
/// of the text if there is none.
pub(crate) fn next_word_start(text: &str, at: usize) -> usize {
    text.split_word_bound_indices()
        .find(|(start, segment)| *start > at && is_word(segment))
        .map_or(text.len(), |(start, _)| start)
}

/// Word under `at` (double click): the segment that holds it, or the
/// segment that ends right at `at` when it is a word and the one at `at`
/// is not, or when the one at `at` is a line break. Between two words, a
/// run of blanks is its own segment. Never a line break: on an empty line,
/// nothing is selected.
pub(crate) fn word_at(text: &str, at: usize) -> Range<usize> {
    let mut previous: Option<(Range<usize>, &str)> = None;
    for (start, segment) in text.split_word_bound_indices() {
        let range = start..start + segment.len();
        if range.contains(&at) {
            let before = previous
                .filter(|(range, before)| range.end == at && !is_line_break(before))
                .filter(|(_, before)| {
                    is_line_break(segment) || (is_word(before) && !is_word(segment))
                });
            return match before {
                Some((range, _)) => range,
                None if is_line_break(segment) => at..at,
                None => range,
            };
        }
        previous = Some((range, segment));
    }
    match previous {
        Some((last, segment)) if !is_line_break(segment) => last,
        Some(_) | None => at..at,
    }
}

/// Line breaks are segments of their own (UAX #29).
fn is_line_break(segment: &str) -> bool {
    segment.contains('\n')
}

/// Start of the written line that holds `at`.
pub(crate) fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |index| index + 1)
}

/// End of the written line that holds `at`, before its line break.
pub(crate) fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |index| at + index)
}

/// A segment is a word if it holds anything but blanks and punctuation:
/// letters, digits, emojis.
fn is_word(segment: &str) -> bool {
    segment
        .chars()
        .any(|c| !c.is_whitespace() && !is_punctuation(c))
}

/// Punctuation of ASCII, Latin-1, the General Punctuation block (apart
/// from its invisible joiners and spaces) and CJK.
fn is_punctuation(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(
            c,
            '\u{a1}'
                | '\u{a7}'
                | '\u{ab}'
                | '\u{b6}'
                | '\u{b7}'
                | '\u{bb}'
                | '\u{bf}'
                | '\u{2010}'..='\u{2027}'
                | '\u{2030}'..='\u{205e}'
                | '\u{3001}'..='\u{3003}'
                | '\u{3008}'..='\u{3011}'
        )
}
