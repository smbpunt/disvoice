//! Cleaning of the texts read from an untrusted page or oEmbed answer
//! (F415, F416): site name, title, description and channel name. The
//! cleaning uses the very rule of the protocol types
//! (`is_refused_in_preview`, `is_preview_mark`), so that its output is
//! always accepted by them.

use disvoice_protocol::{
    BoundedText, MAX_PREVIEW_COMBINING_MARKS, TextRule, is_preview_mark, is_refused_in_preview,
};

/// Last character of a text cut at its maximum length.
const ELLIPSIS: char = '…';

/// Cleans a raw text and builds the bounded type of the protocol: `None`
/// when nothing is left (an empty title is "no title", F416). Entities are
/// already decoded by the caller (HTML only); nothing here is interpreted.
pub(crate) fn clean<R: TextRule>(raw: &str) -> Option<BoundedText<R>> {
    let text = squeeze(raw, R::MAX_CHARS);
    if text.is_empty() {
        return None;
    }
    BoundedText::new(text).ok()
}

/// One pass over the text: blanks (line breaks, U+2028, U+2029 and every
/// other white space) become one space, refused characters (controls,
/// format characters, tags) are removed, runs of combining marks are cut
/// at `MAX_PREVIEW_COMBINING_MARKS`, the edges are trimmed, and a text
/// longer than `max` characters is cut and ends with `…`, counted in `max`.
/// Stops reading once `max + 1` characters are kept.
fn squeeze(raw: &str, max: usize) -> String {
    let mut out = String::new();
    let mut kept = 0;
    let mut marks = 0;
    let mut pending_space = false;
    for c in raw.chars() {
        if c.is_whitespace() {
            pending_space = kept > 0;
            continue;
        }
        if is_refused_in_preview(c) {
            continue;
        }
        if pending_space {
            out.push(' ');
            kept += 1;
            marks = 0;
            pending_space = false;
        }
        if is_preview_mark(c) {
            if marks == MAX_PREVIEW_COMBINING_MARKS {
                continue;
            }
            marks += 1;
        } else {
            marks = 0;
        }
        out.push(c);
        kept += 1;
        if kept > max {
            return cut(&out, max);
        }
    }
    out
}

/// The first `max - 1` characters, trimmed at the end, then `…`.
fn cut(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.truncate(out.trim_end().len());
    out.push(ELLIPSIS);
    out
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{
        MAX_PREVIEW_DESCRIPTION_CHARS, MAX_PREVIEW_LABEL_CHARS, MAX_PREVIEW_TITLE_CHARS,
        PreviewDescriptionRule, PreviewLabelRule, PreviewTitle, PreviewTitleRule,
    };

    use super::*;
    use crate::link_preview::test_random::Xorshift;

    fn title(raw: &str) -> Option<String> {
        clean::<PreviewTitleRule>(raw).map(PreviewTitle::into_inner)
    }

    #[test]
    fn trapped_texts_are_cleaned() {
        let table = [
            // An RLO that reverses an extension: removed, the text reads as written.
            ("photo\u{202E}gpj.exe", Some("photogpj.exe")),
            ("\u{2066}a\u{2069}\u{200E}b\u{200F}c\u{061C}", Some("abc")),
            (
                "zero\u{200B}width\u{200C}\u{200D}\u{2060}\u{FEFF}",
                Some("zerowidth"),
            ),
            // Controls, line breaks and separators.
            (
                "a\u{0}b\u{7}c\u{1B}[31md\u{7F}e\u{85}f",
                Some("abc[31mde f"),
            ),
            (
                "line\none\r\ntwo\u{2028}three\u{2029}four",
                Some("line one two three four"),
            ),
            // Tags U+E0000 to U+E007F (hidden text).
            ("flag\u{E0001}\u{E0068}\u{E0069}\u{E007F}", Some("flag")),
            // Blanks: runs, edges, non-breaking and ideographic spaces.
            ("  \t a \u{A0}\u{3000}  b \u{2003} ", Some("a b")),
            ("a \u{200B} b", Some("a b")),
            // Text that reads as markup stays plain text, character for character.
            (
                "**bold** @everyone :smile: ||x|| <b>",
                Some("**bold** @everyone :smile: ||x|| <b>"),
            ),
            // Empty after cleaning: no title.
            ("", None),
            (" \u{202E}\u{200B}\n\t ", None),
        ];
        for (raw, expected) in table {
            assert_eq!(title(raw).as_deref(), expected, "{raw:?}");
        }
    }

    #[test]
    fn fifty_stacked_combining_marks_keep_four() {
        let raw = format!("Z{}a", "\u{0301}".repeat(50));
        let cleaned = title(&raw).unwrap();
        assert_eq!(cleaned, format!("Z{}a", "\u{0301}".repeat(4)));
        let spaced = format!("{} {}", "\u{0301}".repeat(9), "\u{0301}".repeat(9));
        assert_eq!(
            title(&spaced).unwrap(),
            format!("{} {}", "\u{0301}".repeat(4), "\u{0301}".repeat(4))
        );
    }

    #[test]
    fn long_texts_are_cut_with_an_ellipsis_counted_in_the_length() {
        let raw = "é".repeat(10_000);
        let cleaned = title(&raw).unwrap();
        assert_eq!(cleaned.chars().count(), MAX_PREVIEW_TITLE_CHARS);
        assert!(cleaned.ends_with('…'));
        let exact = "x".repeat(MAX_PREVIEW_TITLE_CHARS);
        assert_eq!(title(&exact).unwrap(), exact);
        // A space before the cut is trimmed, never kept before `…`.
        let spaced = format!(
            "{} {}",
            "a".repeat(MAX_PREVIEW_TITLE_CHARS - 2),
            "b".repeat(10)
        );
        assert_eq!(
            title(&spaced).unwrap(),
            format!("{}…", "a".repeat(MAX_PREVIEW_TITLE_CHARS - 2))
        );
        let description = clean::<PreviewDescriptionRule>(&"d".repeat(10_000)).unwrap();
        assert_eq!(
            description.as_str().chars().count(),
            MAX_PREVIEW_DESCRIPTION_CHARS
        );
        let label = clean::<PreviewLabelRule>(&"l ".repeat(10_000)).unwrap();
        assert_eq!(label.as_str().chars().count(), MAX_PREVIEW_LABEL_CHARS);
        assert!(label.as_str().ends_with("l…"));
    }

    /// Characters a page could use to trap a card, plus any code point.
    fn random_char(rng: &mut Xorshift) -> char {
        const TRAPS: [char; 24] = [
            ' ',
            '\t',
            '\n',
            '\r',
            '\u{0}',
            '\u{7F}',
            '\u{85}',
            '\u{A0}',
            '\u{AD}',
            '\u{0301}',
            '\u{0489}',
            '\u{093F}',
            '\u{200B}',
            '\u{200D}',
            '\u{2028}',
            '\u{2029}',
            '\u{202E}',
            '\u{2066}',
            '\u{3000}',
            '\u{FEFF}',
            '\u{E0041}',
            '\u{E007F}',
            '…',
            'a',
        ];
        if rng.below(2) == 0 {
            TRAPS[rng.below(TRAPS.len())]
        } else {
            let any = u32::try_from(rng.next() % 0x11_0000).unwrap();
            char::from_u32(any).unwrap_or('\u{FFFD}')
        }
    }

    #[test]
    fn property_no_output_has_a_refused_character_nor_exceeds_its_length() {
        let mut rng = Xorshift(0x9E37_79B9_7F4A_7C15);
        for _ in 0..2_000 {
            let len = rng.below(400);
            let raw: String = (0..len).map(|_| random_char(&mut rng)).collect();
            for max in [
                MAX_PREVIEW_LABEL_CHARS,
                MAX_PREVIEW_TITLE_CHARS,
                MAX_PREVIEW_DESCRIPTION_CHARS,
            ] {
                let text = squeeze(&raw, max);
                assert!(text.chars().count() <= max, "{raw:?}");
                assert!(!text.chars().any(is_refused_in_preview), "{raw:?}");
            }
            // Every non-empty output is accepted by the protocol type.
            if !squeeze(&raw, MAX_PREVIEW_TITLE_CHARS).is_empty() {
                assert!(clean::<PreviewTitleRule>(&raw).is_some(), "{raw:?}");
                assert!(clean::<PreviewDescriptionRule>(&raw).is_some(), "{raw:?}");
                assert!(clean::<PreviewLabelRule>(&raw).is_some(), "{raw:?}");
            }
        }
    }
}
