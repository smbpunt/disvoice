//! Lecture d'un événement reçu par l'écoute macOS : type, code de touche,
//! drapeaux ou bouton.

use objc2_core_graphics::{CGEvent, CGEventField, CGEventType};

use super::target::{RIGHT_BUTTON, Seen, modifiers_of};

/// Lit l'événement reçu.
pub(super) fn seen(kind: CGEventType, event: &CGEvent) -> Option<Seen> {
    let field = |field| CGEvent::integer_value_field(Some(event), field);
    let held = modifiers_of(CGEvent::flags(Some(event)));
    Some(match kind {
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => Seen::Lost,
        CGEventType::KeyDown | CGEventType::KeyUp => Seen::Key {
            code: u16::try_from(field(CGEventField::KeyboardEventKeycode)).ok()?,
            down: kind == CGEventType::KeyDown,
            held,
        },
        CGEventType::FlagsChanged => Seen::Flags(CGEvent::flags(Some(event))),
        CGEventType::RightMouseDown | CGEventType::RightMouseUp => Seen::Mouse {
            button: RIGHT_BUTTON,
            down: kind == CGEventType::RightMouseDown,
            held,
        },
        CGEventType::OtherMouseDown | CGEventType::OtherMouseUp => Seen::Mouse {
            button: field(CGEventField::MouseEventButtonNumber),
            down: kind == CGEventType::OtherMouseDown,
            held,
        },
        _ => return None,
    })
}
