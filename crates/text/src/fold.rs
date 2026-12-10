//! Folding (case and accents) and splitting into words (F221).
//!
//! Known limits:
//!
//! - Indic scripts (Devanagari, Bengali…) lose their vowel signs, which
//!   are marks: two words that differ only by them are confused;
//!   confondent ;
//! - compatibility forms (full-width digits `２`, superscripts `²`,
//!   ligatures other than `ﬁ` and `ﬂ`…) are not folded to their ordinary
//!   form: `２０２６` does not find `2026`.

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Folds a text for search: lowercase (`char::to_lowercase`,
/// character by character), canonical decomposition (NFD), marks removed
/// (the whole Mark category, variation selectors included), then `œ`, `æ`,
/// `ß`, `ς`, `ø`, `ł`, `đ`, `ﬁ` and `ﬂ` replaced by `oe`, `ae`, `ss`, `σ`,
/// `o`, `l`, `d`, `fi` and `fl`. A character that carries an enclosing mark
/// (keycaps `1️⃣`, `#️⃣`) becomes a space. The rest (punctuation, emojis)
/// is kept: [`words`] makes them separators.
///
/// `fold(&fold(t)) == fold(t)` for any text `t`.
pub fn fold(text: &str) -> String {
    fold_clusters(text, |_, _| {})
}

/// Folds `text` like [`fold`], and gives for each group (a character and
/// the marks that follow it) its range in `text` and its range in the
/// folded text.
pub(crate) fn fold_clusters(
    text: &str,
    mut each: impl FnMut(Range<usize>, Range<usize>),
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut buffer: Vec<char> = Vec::new();
    // Positions taken from `char_indices`: character boundaries.
    let mut start = 0;
    for (at, c) in text.char_indices().skip(1) {
        if !is_combining_mark(c) {
            fold_cluster(
                &text[start..at],
                &mut buffer,
                &mut out,
                &mut each,
                start..at,
            );
            start = at;
        }
    }
    if start < text.len() {
        fold_cluster(
            &text[start..],
            &mut buffer,
            &mut out,
            &mut each,
            start..text.len(),
        );
    }
    out
}

/// Folds a group and records the mapping of its ranges.
fn fold_cluster(
    cluster: &str,
    buffer: &mut Vec<char>,
    out: &mut String,
    each: &mut impl FnMut(Range<usize>, Range<usize>),
    range: Range<usize>,
) {
    let folded_start = out.len();
    buffer.clear();
    buffer.extend(cluster.chars().flat_map(char::to_lowercase).nfd());
    let mut i = 0;
    while let Some(&c) = buffer.get(i) {
        let mut next = i + 1;
        let mut enclosed = false;
        while let Some(&mark) = buffer.get(next).filter(|&&m| is_combining_mark(m)) {
            enclosed |= is_enclosing_mark(mark);
            next += 1;
        }
        if is_combining_mark(c) {
            // Mark without a base character (start of the text): removed.
        } else if enclosed {
            out.push(' ');
        } else {
            push_folded(c, out);
        }
        i = next;
    }
    each(range, folded_start..out.len());
}

/// Enclosing marks (category Me): the character that carries them becomes a
/// symbol (keycap `1️⃣`), hence a separator.
fn is_enclosing_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0488}'..='\u{0489}'
            | '\u{1ABE}'
            | '\u{20DD}'..='\u{20E0}'
            | '\u{20E2}'..='\u{20E4}'
            | '\u{A670}'..='\u{A672}'
    )
}

/// Folding of a character without a mark: ligatures and letters that NFD
/// does not decompose (hand-written table).
fn push_folded(c: char, out: &mut String) {
    match c {
        'œ' => out.push_str("oe"),
        'æ' => out.push_str("ae"),
        'ß' => out.push_str("ss"),
        'ς' => out.push('σ'),
        'ø' => out.push('o'),
        'ł' => out.push('l'),
        'đ' => out.push('d'),
        'ﬁ' => out.push_str("fi"),
        'ﬂ' => out.push_str("fl"),
        other => out.push(other),
    }
}

/// Character of a word: letter or digit (`char::is_alphanumeric`), except
/// the symbols that Unicode classes among letters: `ℹ`, circled letters
/// (`Ⓐ` to `ⓩ`), squared and negative circled letters (`🄰` to `🆉`).
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
        && !matches!(c, '\u{2139}' | '\u{24B6}'..='\u{24E9}' | '\u{1F130}'..='\u{1F189}')
}

/// Words of a text already folded by [`fold`]: maximal runs of letters and
/// digits. Emojis, punctuation, `_`, apostrophes and formatting markers
/// separate words.
pub fn words(folded: &str) -> impl Iterator<Item = &str> {
    word_ranges(folded)
        .into_iter()
        .map(move |range| &folded[range])
}

/// Ranges (in bytes) of the words of a folded text, in order.
pub(crate) fn word_ranges(folded: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = None;
    for (at, c) in folded.char_indices() {
        match (is_word_char(c), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                ranges.push(from..at);
                start = None;
            }
            (true, Some(_)) | (false, None) => {}
        }
    }
    if let Some(from) = start {
        ranges.push(from..folded.len());
    }
    ranges
}
