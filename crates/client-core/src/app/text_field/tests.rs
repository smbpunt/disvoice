//! Tests of field editing.

mod arrival;
mod clicks;
mod history;
mod motion;
mod units;

use super::*;

fn field(text: &str) -> TextField {
    let mut field = TextField::new(None);
    field.set_text(text);
    field
}

#[test]
fn typing_and_erasing_follow_the_cursor() {
    let mut field = field("salut");
    field.move_left();
    field.replace(None, "X");
    assert_eq!(field.text(), "saluXt");
    field.backspace();
    field.delete();
    assert_eq!(field.text(), "salu");
    field.jump(Motion::LineStart);
    field.delete();
    assert_eq!(field.text(), "alu");
    field.jump(Motion::LineEnd);
    assert_eq!(field.cursor(), 3);
}

#[test]
fn selection_extends_both_ways() {
    let mut field = field("abcd");
    field.select_left();
    field.select_left();
    assert_eq!(field.selected_text(), "cd");
    field.move_right();
    field.select_left();
    field.select_left();
    assert_eq!(field.selected_text(), "cd");
    field.move_left();
    assert_eq!(field.cursor(), 2);
    field.select_right();
    field.select_right();
    field.select_left();
    assert_eq!(field.selected_text(), "c");
    field.select_all();
    field.replace(None, "z");
    assert_eq!(field.text(), "z");
}

#[test]
fn graphemes_are_never_split() {
    let mut field = field("e\u{301}t\u{e9}");
    field.backspace();
    assert_eq!(field.text(), "e\u{301}t");
    field.move_left();
    field.backspace();
    assert_eq!(field.text(), "t");
}

#[test]
fn composition_marks_then_commits() {
    let mut field = field("a");
    field.replace_and_mark(None, "\u{b4}", Some(1..1));
    assert_eq!(field.marked(), Some(1..3));
    assert_eq!(field.cursor(), 3);
    field.replace(None, "\u{e9}");
    assert_eq!(field.text(), "a\u{e9}");
    assert_eq!(field.marked(), None);
}

#[test]
fn utf16_ranges_round_trip() {
    let field = field("a\u{1F600}b");
    assert_eq!(field.range_to_utf16(&(0..6)), 0..4);
    assert_eq!(field.range_from_utf16(&(1..3)), 1..5);
    let mut replaced = field.clone();
    replaced.replace(Some(1..3), "c");
    assert_eq!(replaced.text(), "acb");
}

#[test]
fn masked_fields_map_positions_to_dots() {
    let field = field("ab\u{e9}");
    assert_eq!(field.display_text(true), "\u{2022}\u{2022}\u{2022}");
    assert_eq!(field.display_text(false), "ab\u{e9}");
    assert_eq!(field.to_display(2, true), 6);
    assert_eq!(field.from_display(6, true), 2);
    assert_eq!(field.from_display(9, true), 4);
    assert_eq!(field.to_display(2, false), 2);
}

#[test]
fn limit_truncates_insertions_and_lines_are_joined() {
    let mut field = TextField::new(Some(5));
    field.replace(None, "bonjour");
    assert_eq!(field.text(), "bonjo");
    field.select_left();
    field.replace(None, "ur");
    assert_eq!(field.text(), "bonju");
    field.set_text("a\nb");
    assert_eq!(field.text(), "a b");
}

fn lines(text: &str) -> TextField {
    let mut field = TextField::multiline(None);
    field.set_text(text);
    field
}

/// F197: a paste keeps its line breaks; those of Windows
/// become `\n`, the other control characters are removed,
/// tab excepted. On a single line, nothing changes.
#[test]
fn a_paste_is_cleaned_in_a_multiline_field() {
    let pasted = "un\r\ndeux\rtrois\nquatre\u{7}\tcinq\u{0}\u{1b}";
    let mut field = TextField::multiline(None);
    field.replace(None, pasted);
    assert_eq!(field.text(), "un\ndeux\ntrois\nquatre\tcinq");
    assert_eq!(field.cursor(), field.text().len());
    assert!(field.is_multiline());
    let mut single = TextField::new(None);
    single.replace(None, pasted);
    assert_eq!(single.text(), "un  deux trois quatre\u{7}\tcinq\u{0}\u{1b}");
    assert!(!single.is_multiline());
    // The text taken back from the model and the composition are cleaned the same way.
    let mut field = lines("a\r\nb\u{7}");
    assert_eq!(field.text(), "a\nb");
    field.replace_and_mark(None, "c\rd\u{1}", None);
    assert_eq!(field.text(), "a\nbc\nd");
    assert_eq!(field.marked(), Some(3..6));
}

/// F197: the limit counts the kept line breaks.
#[test]
fn the_limit_counts_kept_line_breaks() {
    let mut field = TextField::multiline(Some(5));
    field.replace(None, "ab\r\ncdef");
    assert_eq!(field.text(), "ab\ncd");
}

/// Start and end of line: the cursor's line in a multi-line
/// field, the whole field on a single line.
#[test]
fn home_and_end_stay_on_the_line_of_the_cursor() {
    let mut field = lines("un\ndeux\ntrois");
    field.move_to(5);
    field.jump(Motion::LineStart);
    assert_eq!(field.cursor(), 3);
    field.jump(Motion::LineEnd);
    assert_eq!(field.cursor(), 7);
    field.move_to(0);
    field.jump(Motion::LineEnd);
    assert_eq!(field.cursor(), 2);
    field.move_to(field.text().len());
    field.jump(Motion::LineStart);
    assert_eq!(field.cursor(), 8);
    // Ligne vide.
    let mut field = lines("a\n\nb");
    field.move_to(2);
    field.jump(Motion::LineStart);
    assert_eq!(field.cursor(), 2);
    field.jump(Motion::LineEnd);
    assert_eq!(field.cursor(), 2);
}

/// A line break is erased and crossed like a character.
#[test]
fn a_line_break_is_one_character() {
    let mut field = lines("a\nb");
    field.move_to(2);
    field.move_left();
    assert_eq!(field.cursor(), 1);
    field.move_to(2);
    field.backspace();
    assert_eq!(field.text(), "ab");
    field.replace(None, "\n");
    assert_eq!(field.text(), "a\nb");
    field.move_to(0);
    field.select_to(3);
    assert_eq!(field.selected_text(), "a\nb");
}

/// F568: the limit of a field that serves several names follows the name.
#[test]
fn the_limit_may_change() {
    let mut field = TextField::new(Some(5));
    field.limit_to(Some(3));
    field.replace(None, "Raids");
    assert_eq!(field.text(), "Rai");
}
