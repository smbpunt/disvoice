//! Tests de l'édition d'un champ.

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
    field.home();
    field.delete();
    assert_eq!(field.text(), "alu");
    field.end();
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
