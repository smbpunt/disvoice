//! Touche caractère sur la disposition active (F143) : quelles touches
//! produisent le caractère choisi, et si Maj est alors exigée.
//!
//! À la saisie, l'interface nomme une touche hors a–z par le caractère
//! qu'elle produit avec les modificateurs tenus, et retire Maj de ceux-ci :
//! Ctrl+Maj+1 en QWERTY arrive « Ctrl+! », Ctrl+Maj+& en AZERTY arrive
//! « Ctrl+1 ». Pour que ce raccourci se déclenche avec exactement ce qui a
//! été tapé, un caractère de la couche Maj exige Maj en plus. Données
//! pures, testées sur tous les systèmes.

use disvoice_client_core::{ModifierKey, Modifiers};

/// Caractères d'une touche sur la disposition active.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyChars {
    /// Code de la touche.
    pub(crate) code: u16,
    /// Caractère sans modificateur.
    pub(crate) base: Option<char>,
    /// Caractère avec Maj seule.
    pub(crate) shifted: Option<char>,
}

/// Couche de la disposition qui porte le caractère d'une touche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Layer {
    /// Sans modificateur (et toutes les touches nommées).
    Base,
    /// Avec Maj.
    Shift,
}

/// Touches qui produisent `wanted`, avec leur couche : sans modificateur,
/// puis avec Maj (une touche déjà retenue sans modificateur ne l'est pas
/// une seconde fois). Vide si aucune.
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

/// Code virtuel et couche d'après la réponse de `VkKeyScanW` de Windows :
/// l'octet bas est le code, le bit 0 de l'octet haut dit « avec Maj ».
/// Les autres bits (Ctrl, Alt : AltGr) restent aux modificateurs choisis.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn split_vk_scan(scan: u16) -> (u16, Layer) {
    let layer = if scan & 0x0100 != 0 {
        Layer::Shift
    } else {
        Layer::Base
    };
    (scan & 0xFF, layer)
}

/// Modificateurs exigés quand la touche est sur `layer` : Maj en plus pour
/// la couche Maj. `None` (push-to-talk, modificateurs ignorés) reste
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

    /// Rangée des chiffres (code 18) et pavé numérique (code 83), « m »
    /// (code 46), en QWERTY et en AZERTY.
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

    /// F143, QWERTY : Ctrl+Maj+1 arrive « Ctrl+! » à la saisie ; il exige
    /// Ctrl et Maj sur la touche 1, et Ctrl+1 seul ne le déclenche pas.
    #[test]
    fn shift_and_a_digit_in_qwerty() {
        let ctrl = Some(Modifiers::from_keys([Control]));
        let [(code, layer)] = find_char(&qwerty(), '!')[..] else {
            panic!("une touche");
        };
        assert_eq!(code, 18);
        assert_eq!(
            with_layer(ctrl, layer),
            Some(Modifiers::from_keys([Control, Shift]))
        );
    }

    /// F143, AZERTY : Ctrl+Maj+& arrive « Ctrl+1 » à la saisie ; sur la
    /// touche &, il exige Ctrl et Maj ; Ctrl+& n'est pas ce raccourci.
    #[test]
    fn shift_and_a_digit_in_azerty() {
        let ctrl = Some(Modifiers::from_keys([Control]));
        let found = find_char(&azerty(), '1');
        let row = found.iter().find(|(code, _)| *code == 18).expect("rangée");
        assert_eq!(
            with_layer(ctrl, row.1),
            Some(Modifiers::from_keys([Control, Shift]))
        );
        // Ctrl+& : touche de la couche sans modificateur, Ctrl seul.
        let [(_, layer)] = find_char(&azerty(), '&')[..] else {
            panic!("une touche");
        };
        assert_eq!(with_layer(ctrl, layer), ctrl);
    }

    /// Windows : `VkKeyScanW` dit si le caractère demande Maj. QWERTY,
    /// « ! » : touche 1 (0x31) avec Maj ; AZERTY, « 1 » : touche 1 avec
    /// Maj, « & » : touche 1 seule.
    #[test]
    fn windows_tells_the_layer_of_a_character() {
        assert_eq!(split_vk_scan(0x0131), (0x31, Layer::Shift));
        assert_eq!(split_vk_scan(0x0031), (0x31, Layer::Base));
        // AltGr (Ctrl+Alt) sans Maj : couche sans modificateur.
        assert_eq!(split_vk_scan(0x0630), (0x30, Layer::Base));
    }

    /// Le push-to-talk ignore toujours les modificateurs (F100).
    #[test]
    fn the_push_to_talk_ignores_the_layer() {
        assert_eq!(with_layer(None, Layer::Shift), None);
        let both = Some(Modifiers::from_keys([Control, Shift]));
        assert_eq!(with_layer(both, Layer::Shift), both);
    }
}
