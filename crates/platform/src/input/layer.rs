//! Character key on the active layout (F143): which keys
//! produce the chosen character, and whether Shift is then required.
//!
//! On capture, the interface names a key outside a–z by the character
//! it produces with the held modifiers, and removes Shift from them:
//! Ctrl+Shift+1 on QWERTY arrives as "Ctrl+!", Ctrl+Shift+& on AZERTY arrives
//! as "Ctrl+1". For this shortcut to fire with exactly what was
//! typed, a character on the Shift layer requires Shift in addition. Pure
//! data, tested on all systems.

use disvoice_client_core::{ModifierKey, Modifiers};

/// Characters of a key on the active layout.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyChars {
    /// Key code.
    pub(crate) code: u16,
    /// Character without modifier.
    pub(crate) base: Option<char>,
    /// Character with Shift alone.
    pub(crate) shifted: Option<char>,
}

/// Layer of the layout that carries a key's character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer {
    /// No modifier (and all named keys).
    Base,
    /// With Shift.
    Shift,
}

/// Keys that produce `wanted`, with their layer: no modifier,
/// then with Shift (a key already kept without modifier is not kept
/// a second time). Empty if none.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn find_char(layout: &[KeyChars], wanted: char) -> Vec<(u16, Layer)> {
    let base = layout
        .iter()
        .filter(|key| key.base == Some(wanted))
        .map(|key| (key.code, Layer::Base));
    let shifted = layout
        .iter()
        .filter(|key| key.shifted == Some(wanted) && key.base != Some(wanted))
        .map(|key| (key.code, Layer::Shift));
    base.chain(shifted).collect()
}

/// Virtual code and layer from the answer of Windows' `VkKeyScanW`:
/// the low byte is the code, bit 0 of the high byte means "with Shift".
/// The other bits (Ctrl, Alt: AltGr) stay with the chosen modifiers.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn split_vk_scan(scan: u16) -> (u16, Layer) {
    let layer = if scan & 0x0100 != 0 {
        Layer::Shift
    } else {
        Layer::Base
    };
    (scan & 0xFF, layer)
}

/// Modifiers required when the key is on `layer`: Shift in addition for
/// the Shift layer. `None` (push-to-talk, modifiers ignored) stays
/// `None`.
pub(crate) fn with_layer(required: Option<Modifiers>, layer: Layer) -> Option<Modifiers> {
    match (required, layer) {
        (Some(modifiers), Layer::Shift) => Some(Modifiers::from_keys(
            modifiers.keys().chain([ModifierKey::Shift]),
        )),
        (_, Layer::Base | Layer::Shift) => required,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ModifierKey::{Control, Shift};

    fn key(code: u16, base: char, shifted: char) -> KeyChars {
        KeyChars {
            code,
            base: Some(base),
            shifted: Some(shifted),
        }
    }

    /// Digit row (code 18) and numeric keypad (code 83), "m"
    /// (code 46), in QWERTY and AZERTY.
    fn qwerty() -> Vec<KeyChars> {
        vec![key(18, '1', '!'), key(83, '1', '1'), key(46, 'm', 'M')]
    }

    fn azerty() -> Vec<KeyChars> {
        vec![key(18, '&', '1'), key(83, '1', '1'), key(41, 'm', 'M')]
    }

    #[test]
    fn a_character_is_found_on_its_layer() {
        assert_eq!(
            find_char(&qwerty(), '1'),
            [(18, Layer::Base), (83, Layer::Base)]
        );
        assert_eq!(find_char(&qwerty(), '!'), [(18, Layer::Shift)]);
        assert_eq!(find_char(&qwerty(), 'm'), [(46, Layer::Base)]);
        assert_eq!(
            find_char(&azerty(), '1'),
            [(83, Layer::Base), (18, Layer::Shift)]
        );
        assert_eq!(find_char(&azerty(), '&'), [(18, Layer::Base)]);
        assert_eq!(find_char(&azerty(), 'é'), []);
    }

    /// F143, QWERTY: Ctrl+Shift+1 arrives as "Ctrl+!" on capture; it requires
    /// Ctrl and Shift on key 1, and Ctrl+1 alone does not trigger it.
    #[test]
    fn shift_and_a_digit_in_qwerty() {
        let ctrl = Some(Modifiers::from_keys([Control]));
        let [(code, layer)] = find_char(&qwerty(), '!')[..] else {
            panic!("one key");
        };
        assert_eq!(code, 18);
        assert_eq!(
            with_layer(ctrl, layer),
            Some(Modifiers::from_keys([Control, Shift]))
        );
    }

    /// F143, AZERTY: Ctrl+Shift+& arrives as "Ctrl+1" on capture; on
    /// key &, it requires Ctrl and Shift; Ctrl+& is not this shortcut.
    #[test]
    fn shift_and_a_digit_in_azerty() {
        let ctrl = Some(Modifiers::from_keys([Control]));
        let found = find_char(&azerty(), '1');
        let row = found.iter().find(|(code, _)| *code == 18).expect("row");
        assert_eq!(
            with_layer(ctrl, row.1),
            Some(Modifiers::from_keys([Control, Shift]))
        );
        // Ctrl+&: key of the no-modifier layer, Ctrl alone.
        let [(_, layer)] = find_char(&azerty(), '&')[..] else {
            panic!("one key");
        };
        assert_eq!(with_layer(ctrl, layer), ctrl);
    }

    /// Windows: `VkKeyScanW` says whether the character needs Shift. QWERTY,
    /// "!": key 1 (0x31) with Shift; AZERTY, "1": key 1 with
    /// Shift, "&": key 1 alone.
    #[test]
    fn windows_tells_the_layer_of_a_character() {
        assert_eq!(split_vk_scan(0x0131), (0x31, Layer::Shift));
        assert_eq!(split_vk_scan(0x0031), (0x31, Layer::Base));
        // AltGr (Ctrl+Alt) without Shift: no-modifier layer.
        assert_eq!(split_vk_scan(0x0630), (0x30, Layer::Base));
    }

    /// Push-to-talk always ignores modifiers (F100).
    #[test]
    fn the_push_to_talk_ignores_the_layer() {
        assert_eq!(with_layer(None, Layer::Shift), None);
        let both = Some(Modifiers::from_keys([Control, Shift]));
        assert_eq!(with_layer(both, Layer::Shift), both);
    }
}
