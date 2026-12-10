//! Undo and redo (F225).

use super::super::history::{Edit, MAX_STEPS};
use super::super::{Motion, Rewrite, TextField};
use crate::app::FieldView;

/// Types `text` one character at a time, as the keyboard does.
fn type_in(field: &mut TextField, text: &str) {
    let mut buffer = [0; 4];
    for c in text.chars() {
        field.replace(None, c.encode_utf8(&mut buffer));
    }
}

fn composer() -> TextField {
    TextField::multiline(Some(2000))
}

/// A run of typing is one step, even across words; a cursor move ends it.
#[test]
fn a_run_of_typing_is_undone_at_once() {
    let mut field = composer();
    type_in(&mut field, "salut à tous");
    field.jump(Motion::LineStart);
    type_in(&mut field, "Oh, ");
    assert_eq!(field.text(), "Oh, salut à tous");
    assert!(field.undo());
    assert_eq!((field.text(), field.cursor()), ("salut à tous", 0));
    assert!(field.undo());
    assert_eq!(field.text(), "");
    assert!(!field.undo());
    assert!(field.redo());
    assert_eq!((field.text(), field.cursor()), ("salut à tous", 13));
    assert!(field.redo());
    assert_eq!(field.text(), "Oh, salut à tous");
    assert!(!field.redo());
}

/// Backspaces in a row are one step, deletes in a row another; typing
/// over a selection starts a step of its own.
#[test]
fn runs_of_erasing_are_grouped() {
    let mut field = composer();
    type_in(&mut field, "abcdef");
    field.backspace();
    field.backspace();
    field.move_to(0);
    field.delete();
    field.delete();
    assert_eq!(field.text(), "cd");
    field.select_all();
    type_in(&mut field, "xy");
    assert_eq!(field.text(), "xy");
    assert!(field.undo());
    assert_eq!((field.text(), field.selection()), ("cd", 0..2));
    assert!(field.undo());
    assert_eq!((field.text(), field.cursor()), ("abcd", 0));
    assert!(field.undo());
    assert_eq!((field.text(), field.cursor()), ("abcdef", 6));
    assert!(field.undo());
    assert_eq!(field.text(), "");
}

/// A paste, a cut and a word erased are each one step of their own,
/// even in the middle of typing; the selection comes back with them.
#[test]
fn a_paste_is_one_step() {
    let mut field = composer();
    type_in(&mut field, "ab");
    field.paste("coller\r\nici");
    type_in(&mut field, "cd");
    assert_eq!(field.text(), "abcoller\nicicd");
    assert!(field.undo());
    assert_eq!(field.text(), "abcoller\nici");
    assert!(field.undo());
    assert_eq!(field.text(), "ab");
    field.select_left();
    field.erase_selection();
    field.erase(Motion::WordStart);
    assert_eq!(field.text(), "");
    assert!(field.undo());
    assert_eq!(field.text(), "a");
    assert!(field.undo());
    assert_eq!((field.text(), field.selection()), ("ab", 1..2));
}

/// A new edit after an undo loses what could be redone.
#[test]
fn redo_is_lost_after_typing() {
    let mut field = composer();
    type_in(&mut field, "un");
    field.jump(Motion::TextEnd);
    type_in(&mut field, " deux");
    assert!(field.undo());
    type_in(&mut field, "!");
    assert!(!field.redo());
    assert_eq!(field.text(), "un!");
    // Moving the cursor keeps it.
    assert!(field.undo());
    field.jump(Motion::TextStart);
    assert!(field.redo());
    assert_eq!(field.text(), "un!");
}

/// A dead key or an input method: the composed text never reaches the
/// history; the committed text joins the typing around it.
#[test]
fn a_composition_is_not_a_step() {
    let mut field = composer();
    type_in(&mut field, "caf");
    field.replace_and_mark(None, "\u{b4}", Some(1..1));
    field.replace_and_mark(None, "\u{b4}", Some(1..1));
    assert!(!field.undo(), "no undo while composing");
    field.replace(None, "\u{e9}");
    type_in(&mut field, "s");
    assert_eq!(field.text(), "cafés");
    assert!(field.undo());
    assert_eq!(field.text(), "");
    assert!(field.redo());
    assert_eq!(field.text(), "cafés");
    // An input method committed by `unmark`, after a cursor move: one
    // step of its own.
    field.jump(Motion::TextStart);
    field.replace_and_mark(None, "に", None);
    field.replace_and_mark(None, "日本", None);
    field.unmark();
    assert_eq!(field.text(), "日本cafés");
    assert!(field.undo());
    assert_eq!((field.text(), field.cursor()), ("cafés", 0));
    // A composition given up leaves nothing.
    field.replace_and_mark(None, "\u{b4}", None);
    field.replace_and_mark(None, "", None);
    field.unmark();
    assert!(field.undo());
    assert_eq!(field.text(), "");
}

/// A dead key given up (marked text emptied, no `unmark` yet): undo works
/// at once and empties the field.
#[test]
fn undo_works_after_a_composition_given_up() {
    let mut field = composer();
    type_in(&mut field, "abc");
    field.replace_and_mark(None, "\u{b4}", None);
    field.replace_and_mark(None, "", None);
    assert_eq!((field.text(), field.marked()), ("abc", None));
    assert!(field.undo());
    assert_eq!(field.text(), "");
    assert!(field.redo());
    assert_eq!(field.text(), "abc");
}

/// An accent chosen by a long press replaces the character just typed:
/// it stays in the run of typing.
#[test]
fn a_long_press_accent_joins_the_typing() {
    let mut field = composer();
    type_in(&mut field, "cafe");
    field.replace(Some(3..4), "\u{e9}");
    type_in(&mut field, "s");
    assert_eq!(field.text(), "caf\u{e9}s");
    assert!(field.undo());
    assert_eq!(field.text(), "");
    // Replacing anything else is a step of its own.
    type_in(&mut field, "abc");
    field.replace(Some(0..1), "x");
    assert!(field.undo());
    assert_eq!(field.text(), "abc");
}

/// The history keeps the last steps only.
#[test]
fn the_history_is_bounded() {
    let mut field = composer();
    for _ in 0..MAX_STEPS + 20 {
        type_in(&mut field, "a");
        field.move_left();
        field.move_right();
    }
    let mut undone = 0;
    while field.undo() {
        undone += 1;
    }
    assert_eq!(undone, MAX_STEPS);
    assert_eq!(field.text(), "a".repeat(20));
}

fn view(text: &str, revision: u64, rewrite: Rewrite) -> FieldView {
    FieldView {
        text: text.to_owned(),
        revision,
        cursor: None,
        anchor: None,
        rewrite,
    }
}

/// A toolbar button, a completion or an emoji (the model rewrites the
/// field for the user) is one step, its selection restored with it.
#[test]
fn a_change_made_by_the_application_is_one_step() {
    let mut field = composer();
    type_in(&mut field, "un mot");
    field.move_to(3);
    field.select_to(6);
    let bold = FieldView {
        cursor: Some(8),
        anchor: Some(5),
        ..view("un **mot**", 1, Rewrite::Edit)
    };
    field.sync(&bold);
    assert_eq!((field.text(), field.selected_text()), ("un **mot**", "mot"));
    assert!(field.undo());
    assert_eq!((field.text(), field.selected_text()), ("un mot", "mot"));
    assert!(field.redo());
    assert_eq!((field.text(), field.selected_text()), ("un **mot**", "mot"));
    assert!(field.undo());
    assert!(field.undo());
    assert_eq!(field.text(), "");
}

/// When the application empties or replaces the field (message sent,
/// form opened), the history starts afresh.
#[test]
fn the_history_is_cleared_when_the_application_resets_the_field() {
    let mut field = composer();
    type_in(&mut field, "envoyé");
    field.sync(&view("", 2, Rewrite::Reset));
    assert_eq!(field.text(), "");
    assert!(!field.undo());
    type_in(&mut field, "x");
    field.set_text("brouillon");
    assert!(!field.undo());
}

/// Edits between two texts, from their common start and end, on
/// character boundaries.
#[test]
fn the_edit_between_two_texts() {
    let edit = |old, new| Edit::between(old, new).map(|e| (e.at, e.removed, e.inserted));
    assert_eq!(edit("abc", "abc"), None);
    let found = Edit::between("un mot", "un **mot**").expect("edit");
    let mut text = "un mot".to_owned();
    text.replace_range(found.at..found.at + found.removed.len(), &found.inserted);
    assert_eq!(text, "un **mot**");
    // é (C3 A9) and è (C3 A8) share their first byte: never split.
    assert_eq!(
        edit("\u{e9}", "\u{e8}"),
        Some((0, "\u{e9}".to_owned(), "\u{e8}".to_owned()))
    );
    assert_eq!(edit("aa", "a"), Some((1, "a".to_owned(), String::new())));
}
