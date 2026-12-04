//! Lecture d'un événement reçu par l'écoute macOS : type, code de touche,
//! caractère produit, drapeaux ou bouton.

use objc2_core_graphics::{CGEvent, CGEventField, CGEventType};

use super::target::{MacTarget, RIGHT_BUTTON, Seen};

/// Lit l'événement reçu.
pub(super) fn seen(kind: CGEventType, event: &CGEvent, target: MacTarget) -> Option<Seen> {
    let field = |field| CGEvent::integer_value_field(Some(event), field);
    Some(match kind {
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => Seen::Lost,
        CGEventType::KeyDown | CGEventType::KeyUp => {
            let down = kind == CGEventType::KeyDown;
            Seen::Key {
                code: u16::try_from(field(CGEventField::KeyboardEventKeycode)).ok()?,
                down,
                text: match target {
                    MacTarget::Char(_) if down => typed_char(event),
                    _ => None,
                },
            }
        }
        CGEventType::FlagsChanged => Seen::Flags(CGEvent::flags(Some(event))),
        CGEventType::RightMouseDown | CGEventType::RightMouseUp => Seen::Mouse {
            button: RIGHT_BUTTON,
            down: kind == CGEventType::RightMouseDown,
        },
        CGEventType::OtherMouseDown | CGEventType::OtherMouseUp => Seen::Mouse {
            button: field(CGEventField::MouseEventButtonNumber),
            down: kind == CGEventType::OtherMouseDown,
        },
        _ => return None,
    })
}

/// Caractère produit par la touche, en minuscule ; `None` s'il y en a
/// plusieurs ou aucun (touche morte).
fn typed_char(event: &CGEvent) -> Option<char> {
    let mut units = [0u16; 4];
    let mut length = 0;
    // SAFETY: tampon de 4 unités UTF-16 et longueur valides pendant
    // l'appel ; le système écrit au plus 4 unités.
    unsafe {
        CGEvent::keyboard_get_unicode_string(
            Some(event),
            units.len() as _,
            &mut length,
            units.as_mut_ptr(),
        );
    }
    let length = usize::try_from(length).ok()?.min(units.len());
    let mut chars = char::decode_utf16(units[..length].iter().copied());
    let single = chars.next()?.ok()?;
    if chars.next().is_some() {
        return None;
    }
    single.to_lowercase().next()
}
