//! Button of the pinned list, checked on its text (the client has no
//! rendering in tests).

use super::section;

/// F218: without a pinned message there is no button at all, not a disabled
/// one; the model alone decides.
#[test]
fn the_button_is_absent_when_the_model_hides_it() {
    let button = section(include_str!("../pins.rs"), "fn header_button(", "\n}");
    assert!(button.contains("match chat.pins"));
    assert!(button.contains("PinsButton::Hidden => return None"));
    assert!(include_str!("../chat.rs").contains(".children(pins::header_button("));
}
