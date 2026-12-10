//! Words and lines of a text (F225).

use super::super::units::{
    line_end, line_start, next_word_end, next_word_start, previous_word_start, word_at,
};

/// Byte offset of the first `needle` in `text`.
fn at(text: &str, needle: &str) -> usize {
    text.find(needle).expect("needle in text")
}

/// Every word end and start met by repeated moves, from one end.
fn ends(text: &str) -> Vec<&str> {
    let (mut cursor, mut seen) = (0, Vec::new());
    while cursor < text.len() {
        let next = next_word_end(text, cursor);
        seen.push(&text[cursor..next]);
        cursor = next;
    }
    seen
}

fn starts(text: &str) -> Vec<&str> {
    let (mut cursor, mut seen) = (text.len(), Vec::new());
    while cursor > 0 {
        let previous = previous_word_start(text, cursor);
        seen.push(&text[previous..cursor]);
        cursor = previous;
    }
    seen
}

/// Accents (composed or not), an apostrophe inside a word, punctuation
/// and blanks skipped before the word.
#[test]
fn words_skip_blanks_and_punctuation() {
    let text = "Ça va, l'été\u{301} ?! «oui»";
    assert_eq!(ends(text), ["Ça", " va", ", l'été\u{301}", " ?! «oui", "»"]);
    assert_eq!(starts(text), ["oui»", "l'été\u{301} ?! «", "va, ", "Ça "]);
}

/// Emojis are words; composed ones (skin tone, family, flag) are never
/// split.
#[test]
fn emojis_are_words_and_stay_whole() {
    let text = "a 👍🏽 👨\u{200d}👩\u{200d}👧 🇫🇷!";
    assert_eq!(
        ends(text),
        ["a", " 👍🏽", " 👨\u{200d}👩\u{200d}👧", " 🇫🇷", "!"]
    );
    assert_eq!(
        starts(text),
        ["🇫🇷!", "👨\u{200d}👩\u{200d}👧 ", "👍🏽 ", "a "]
    );
}

/// Words cross written lines; digits and underscores are words.
#[test]
fn words_cross_lines() {
    let text = "un\n\n  deux_3 4,5";
    assert_eq!(next_word_end(text, 2), at(text, "deux") + "deux_3".len());
    assert_eq!(previous_word_start(text, at(text, "deux")), 0);
    assert_eq!(ends(text), ["un", "\n\n  deux_3", " 4,5"]);
}

/// No word at all: to the ends of the text.
#[test]
fn without_words_moves_go_to_the_ends() {
    assert_eq!(next_word_end("  ...", 0), 5);
    assert_eq!(previous_word_start("  ...", 5), 0);
    assert_eq!(next_word_end("", 0), 0);
    assert_eq!(previous_word_start("", 0), 0);
}

/// Double click: the word under the click, the word just before a blank,
/// the run of blanks between words, a sign alone.
#[test]
fn the_word_at_a_point() {
    let text = "Ça va,  l'été 👍🏽";
    let range = |needle: &str| at(text, needle)..at(text, needle) + needle.len();
    assert_eq!(word_at(text, 1), range("Ça"));
    assert_eq!(word_at(text, at(text, " va")), range("Ça"));
    assert_eq!(word_at(text, at(text, "été")), range("l'été"));
    assert_eq!(word_at(text, at(text, ",")), range("va"));
    assert_eq!(word_at(text, at(text, ",") + 1), range("  "));
    assert_eq!(word_at(text, at(text, "👍")), range("👍🏽"));
    assert_eq!(word_at(text, text.len()), range("👍🏽"));
    assert_eq!(word_at("?!", 1), 1..2);
    assert_eq!(word_at("", 0), 0..0);
}

/// Written lines: their start and their end, before the line break.
#[test]
fn written_lines() {
    let text = "un\n\ndeux";
    assert_eq!((line_start(text, 1), line_end(text, 1)), (0, 2));
    assert_eq!((line_start(text, 3), line_end(text, 3)), (3, 3));
    assert_eq!((line_start(text, 6), line_end(text, 6)), (4, 8));
    assert_eq!((line_start(text, 8), line_end(text, 8)), (4, 8));
}

/// Double click never selects a line break: nothing on an empty line, the
/// sign before it at the end of a line.
#[test]
fn the_word_at_a_point_never_holds_a_line_break() {
    let text = "un, deux  trois\n\nfin";
    assert_eq!(word_at(text, 16), 16..16);
    assert_eq!(word_at(text, 15), at(text, "trois")..15);
    let text = "salut!\nfin";
    assert_eq!(word_at(text, 6), 5..6);
    assert_eq!(word_at("un\n", 3), 3..3);
    assert_eq!(word_at("\n", 0), 0..0);
}

/// Ctrl+→ on Windows: start of the next word, the rest of the current
/// word, blanks and signs skipped; across lines; to the end without one.
#[test]
fn the_start_of_the_next_word() {
    let text = "Ça va, l'été\n\n👍🏽 fin.";
    let mut cursor = 0;
    let mut stops = Vec::new();
    while cursor < text.len() {
        cursor = next_word_start(text, cursor);
        stops.push(&text[cursor..]);
    }
    assert_eq!(
        stops,
        [
            "va, l'été\n\n👍🏽 fin.",
            "l'été\n\n👍🏽 fin.",
            "👍🏽 fin.",
            "fin.",
            ""
        ]
    );
    assert_eq!(next_word_start(text, 1), at(text, "va"));
    assert_eq!(next_word_start("  ", 0), 2);
}
