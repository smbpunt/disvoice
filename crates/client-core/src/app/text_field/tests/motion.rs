//! Moves, selection and erasing by word, line and text (F225).

use super::super::{Motion, TextField};

fn single(text: &str) -> TextField {
    let mut field = TextField::new(None);
    field.set_text(text);
    field
}

fn multi(text: &str) -> TextField {
    let mut field = TextField::multiline(None);
    field.set_text(text);
    field
}

fn masked(text: &str) -> TextField {
    let mut field = TextField::new(None).with_mask();
    field.set_text(text);
    field
}

fn at(text: &str, needle: &str) -> usize {
    text.find(needle).expect("needle in text")
}

/// ⌥← / ⌥→ (Ctrl+← / Ctrl+→): word by word, accents and emojis whole.
#[test]
fn moving_by_word() {
    let text = "Ça va, 👍🏽 été";
    let mut field = single(text);
    field.jump(Motion::WordStart);
    assert_eq!(field.cursor(), at(text, "été"));
    field.jump(Motion::WordStart);
    assert_eq!(field.cursor(), at(text, "👍"));
    field.jump(Motion::WordStart);
    assert_eq!(field.cursor(), at(text, "va"));
    field.jump(Motion::WordEnd);
    assert_eq!(field.cursor(), at(text, ","));
    field.jump(Motion::WordEnd);
    assert_eq!(field.cursor(), at(text, " été"));
    // From a selection, the move starts at the side it goes towards.
    field.move_to(at(text, "va"));
    field.select_through(Motion::WordEnd);
    field.jump(Motion::WordStart);
    assert_eq!(field.cursor(), 0);
    field.select_through(Motion::WordEnd);
    field.jump(Motion::WordEnd);
    assert_eq!(field.cursor(), at(text, ","));
    assert!(field.selection().is_empty());
}

/// Shift + ⌥← / ⌥→: the selection grows and shrinks word by word.
#[test]
fn selecting_by_word() {
    let text = "un deux trois";
    let mut field = single(text);
    field.select_through(Motion::WordStart);
    field.select_through(Motion::WordStart);
    assert_eq!(field.selected_text(), "deux trois");
    field.select_through(Motion::WordEnd);
    assert_eq!(field.selected_text(), " trois");
    field.move_to(0);
    field.select_through(Motion::WordEnd);
    field.select_through(Motion::WordEnd);
    assert_eq!(field.selected_text(), "un deux");
}

/// ⌥⌫ / ⌥Suppr (Ctrl+Retour arrière / Ctrl+Suppr): the word before or
/// after the cursor, its punctuation and blanks with it; a selection
/// alone if there is one.
#[test]
fn erasing_by_word() {
    let mut field = single("l'été, 👨\u{200d}👩\u{200d}👧 fini");
    field.erase(Motion::WordStart);
    assert_eq!(field.text(), "l'été, 👨\u{200d}👩\u{200d}👧 ");
    field.erase(Motion::WordStart);
    assert_eq!(field.text(), "l'été, ");
    field.move_to(0);
    field.erase(Motion::WordEnd);
    assert_eq!(field.text(), ", ");
    field.erase(Motion::WordEnd);
    assert_eq!(field.text(), "");
    field.erase(Motion::WordStart);
    assert_eq!(field.text(), "");
    let mut field = single("un deux trois");
    field.move_to(3);
    field.select_to(5);
    field.erase(Motion::WordStart);
    assert_eq!(field.text(), "un ux trois");
}

/// Words go across lines in a multiline field.
#[test]
fn words_across_lines() {
    let text = "un.\n\n  deux";
    let mut field = multi(text);
    field.move_to(2);
    field.jump(Motion::WordEnd);
    assert_eq!(field.cursor(), text.len());
    field.erase(Motion::WordStart);
    assert_eq!(field.text(), "un.\n\n  ");
    field.erase(Motion::WordStart);
    assert_eq!(field.text(), "");
}

/// ⌘← / ⌘→ (Home / End), with Shift to select: the written line of the
/// cursor; ⌘↑ / ⌘↓ (Ctrl+Home / Ctrl+End): the whole text.
#[test]
fn lines_and_text() {
    let text = "un\ndeux trois\ncinq";
    let mut field = multi(text);
    field.move_to(at(text, "trois"));
    field.select_through(Motion::LineStart);
    assert_eq!(field.selected_text(), "deux ");
    field.select_through(Motion::LineEnd);
    assert_eq!(field.selected_text(), "trois");
    field.jump(Motion::LineEnd);
    assert_eq!(field.cursor(), at(text, "\ncinq"));
    field.select_through(Motion::TextStart);
    assert_eq!(field.selected_text(), "un\ndeux trois");
    field.select_through(Motion::TextEnd);
    assert_eq!(field.selected_text(), "\ncinq");
    field.jump(Motion::TextStart);
    assert_eq!(field.cursor(), 0);
    field.jump(Motion::TextEnd);
    assert_eq!(field.cursor(), text.len());
    // On one line, the line is the whole field.
    let mut field = single("un deux");
    field.move_to(3);
    field.select_through(Motion::LineStart);
    assert_eq!(field.selected_text(), "un ");
    field.select_through(Motion::LineEnd);
    assert_eq!(field.selected_text(), "deux");
}

/// ⌘⌫: up to the start of the line; at the start, the line break before.
#[test]
fn erasing_to_the_start_of_the_line() {
    let mut field = multi("un\ndeux trois");
    field.erase(Motion::LineStart);
    assert_eq!(field.text(), "un\n");
    field.erase(Motion::LineStart);
    assert_eq!(field.text(), "un");
    field.erase(Motion::LineStart);
    assert_eq!(field.text(), "");
    field.erase(Motion::LineStart);
    assert_eq!(field.text(), "");
}

/// Masked field: every word move goes to an end of the field, every word
/// erase empties the side of the cursor; nothing tells where the words
/// are.
#[test]
fn a_masked_field_is_one_word() {
    let text = "mot de passe, été";
    let mut field = masked(text);
    field.move_to(at(text, "passe") + 1);
    field.jump(Motion::WordStart);
    assert_eq!(field.cursor(), 0);
    field.jump(Motion::WordEnd);
    assert_eq!(field.cursor(), text.len());
    field.move_to(at(text, "de"));
    field.select_through(Motion::WordEnd);
    assert_eq!(field.selected_text(), "de passe, été");
    field.move_to(at(text, "passe"));
    field.erase(Motion::WordStart);
    assert_eq!(field.text(), "passe, été");
    field.move_to(2);
    field.erase(Motion::WordEnd);
    assert_eq!(field.text(), "pa");
}

/// The existing keys still behave the same: arrows, Shift + arrows,
/// Backspace and Delete by grapheme, select all.
#[test]
fn grapheme_keys_are_unchanged() {
    let mut field = single("a👍🏽e\u{301}");
    field.move_left();
    assert_eq!(field.cursor(), at(field.text(), "e"));
    field.select_left();
    assert_eq!(field.selected_text(), "👍🏽");
    field.move_right();
    assert_eq!(field.cursor(), at(field.text(), "e"));
    field.backspace();
    assert_eq!(field.text(), "ae\u{301}");
    field.delete();
    assert_eq!(field.text(), "a");
    field.select_all();
    field.select_right();
    assert_eq!(field.selected_text(), "a");
}

/// Windows: Ctrl+→ to the start of the next word, Ctrl+Maj+→ selects up
/// to it, Ctrl+Suppr erases up to it, blanks included. A masked field
/// still goes to its end.
#[test]
fn windows_words_end_at_the_next_start() {
    let text = "un deux, trois";
    let mut field = single(text);
    field.move_to(0);
    field.jump(Motion::NextWordStart);
    assert_eq!(field.cursor(), at(text, "deux"));
    field.select_through(Motion::NextWordStart);
    assert_eq!(field.selected_text(), "deux, ");
    field.move_to(1);
    field.erase(Motion::NextWordStart);
    assert_eq!(field.text(), "udeux, trois");
    let mut field = masked(text);
    field.move_to(0);
    field.jump(Motion::NextWordStart);
    assert_eq!(field.cursor(), text.len());
}
