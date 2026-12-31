//! F276, F568: Tab, Shift+Tab and a pencil select the value of the field they
//! reach; a click places the caret; an empty field is left as it is.

use super::super::*;
use super::field;

/// Reached by Tab (or Shift+Tab, the same arrival) with a value: all of it
/// is selected and typing replaces it.
#[test]
fn tab_selects_a_filled_field_and_typing_replaces_it() {
    let mut port = field("7443");
    port.move_to(2);
    port.arrive(FocusArrival::Tab);
    assert_eq!((port.selection(), port.cursor()), (0..4, 4));
    port.replace(None, "8");
    assert_eq!((port.text(), port.cursor()), ("8", 1));
    // One character is enough (just above empty).
    let mut short = field("a");
    short.arrive(FocusArrival::Tab);
    assert_eq!(short.selected_text(), "a");
    // A masked field too.
    let mut password = TextField::new(None).with_mask();
    password.set_text("secret");
    password.arrive(FocusArrival::Tab);
    assert_eq!(password.selection(), 0..6);
}

/// F568: a pencil opens the field on a name: all of it is selected and typing
/// replaces it; a group without a name opens an empty field.
#[test]
fn a_pencil_selects_the_name_it_opens() {
    let mut name = field("Général");
    name.move_to(0);
    name.arrive(FocusArrival::Opened);
    assert_eq!(name.selected_text(), "Général");
    name.replace(None, "Raid");
    assert_eq!(name.text(), "Raid");
    let mut unnamed = TextField::new(None);
    let before = unnamed.clone();
    unnamed.arrive(FocusArrival::Opened);
    assert_eq!(unnamed, before);
}

/// An empty field (just below one character) stays as it is.
#[test]
fn tab_into_an_empty_field_changes_nothing() {
    let mut empty = TextField::new(None);
    let before = empty.clone();
    empty.arrive(FocusArrival::Tab);
    assert_eq!(empty, before);
    empty.replace(None, "x");
    assert_eq!(empty.text(), "x");
}

/// Placed by the application, or reached by a click: the caret stays
/// where it is, nothing is selected.
#[test]
fn placed_focus_and_clicks_select_nothing() {
    let mut host = field("chat.example.org");
    host.move_to(4);
    host.arrive(FocusArrival::Placed);
    assert_eq!((host.selection(), host.cursor()), (4..4, 4));
    host.click(2, 1);
    assert_eq!((host.selection(), host.cursor()), (2..2, 2));
}
