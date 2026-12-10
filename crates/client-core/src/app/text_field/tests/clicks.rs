//! Single, double and triple clicks (F225).

use super::super::TextField;

fn at(text: &str, needle: &str) -> usize {
    text.find(needle).expect("needle in text")
}

/// One click places the cursor; two select the word; three the written
/// line, without its line break.
#[test]
fn clicks_select_a_word_then_a_line() {
    let text = "Ça va, l'été\ndeuxième 👍🏽 ligne\n";
    let mut field = TextField::multiline(None);
    field.set_text(text);
    field.click(at(text, "été") + 2, 1);
    assert_eq!(field.selection(), 12..12);
    field.click(at(text, "été") + 2, 2);
    assert_eq!(field.selected_text(), "l'été");
    field.click(at(text, "va"), 2);
    assert_eq!(field.selected_text(), "va");
    field.click(at(text, "👍"), 2);
    assert_eq!(field.selected_text(), "👍🏽");
    field.click(at(text, "👍"), 3);
    assert_eq!(field.selected_text(), "deuxième 👍🏽 ligne");
    field.click(at(text, "Ça"), 3);
    assert_eq!(field.selected_text(), "Ça va, l'été");
    // Empty last line: nothing to select.
    field.click(text.len(), 3);
    assert_eq!(field.selection(), text.len()..text.len());
    // Past a series of three, still the line.
    field.click(1, 4);
    assert_eq!(field.selected_text(), "Ça va, l'été");
}

/// In a masked field, a double or a triple click selects everything.
#[test]
fn clicks_in_a_masked_field_select_everything() {
    let mut field = TextField::new(None).with_mask();
    field.set_text("mot de passe");
    field.click(5, 2);
    assert_eq!(field.selection(), 0..12);
    field.click(5, 1);
    assert_eq!(field.selection(), 5..5);
    field.click(5, 3);
    assert_eq!(field.selection(), 0..12);
}
