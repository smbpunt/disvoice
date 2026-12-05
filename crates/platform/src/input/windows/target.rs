//! Traduction des saisies Windows : ce que l'écoute guette et l'effet de
//! chaque saisie reçue, testables sans clavier.

use disvoice_client_core::{
    InputBinding, InputError, InputEvent, ModifierKey, Modifiers, MouseButton,
};
use windows::Win32::UI::Input::KeyboardAndMouse::VkKeyScanW;
use windows::Win32::UI::WindowsAndMessaging::{
    RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP, RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP,
    RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_UP, RI_MOUSE_RIGHT_BUTTON_DOWN,
    RI_MOUSE_RIGHT_BUTTON_UP,
};

use super::super::keymap::{self, Target};
use super::super::layer::{Layer, split_vk_scan};

/// Usage Raw Input du clavier.
const USAGE_KEYBOARD: u16 = 0x06;
/// Usage Raw Input de la souris.
const USAGE_MOUSE: u16 = 0x02;
/// Codes virtuels des boutons de souris (`VK_RBUTTON`…).
const VK_RBUTTON: u16 = 0x02;
const VK_MBUTTON: u16 = 0x04;
const VK_XBUTTON1: u16 = 0x05;
const VK_XBUTTON2: u16 = 0x06;
/// Codes virtuels génériques des modificateurs, et de leurs côtés.
const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_LSHIFT: u16 = 0xA0;
const VK_RSHIFT: u16 = 0xA1;
const VK_LCONTROL: u16 = 0xA2;
const VK_RCONTROL: u16 = 0xA3;
const VK_LMENU: u16 = 0xA4;
const VK_RMENU: u16 = 0xA5;
/// Codes virtuels des touches Windows gauche et droite.
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;
/// Code de balayage de Maj droite.
const SCAN_RSHIFT: u16 = 0x36;

/// Ce que l'écoute guette, en termes de Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WinTarget {
    /// Codes virtuels de la touche (deux pour la touche Windows), et la
    /// couche de la disposition qui porte le caractère choisi (touche
    /// nommée ou modificateur : sans modificateur).
    Keys(Vec<u16>, Layer),
    /// Bouton de souris : drapeaux Raw Input d'appui et de relâchement,
    /// et code virtuel du bouton pour relire son état.
    Mouse { down: u16, up: u16, vk: u16 },
}

impl WinTarget {
    pub(super) fn of(binding: &InputBinding) -> Result<Self, InputError> {
        Ok(
            match keymap::target(binding).ok_or(InputError::InvalidKey)? {
                Target::Named(key) => Self::Keys(vec![key.windows_vk()], Layer::Base),
                Target::Modifier(modifier) => {
                    Self::Keys(modifier.windows_vks().to_vec(), Layer::Base)
                }
                Target::Char(single) => {
                    let (vk, layer) = char_vk(single)?;
                    Self::Keys(vec![vk], layer)
                }
                Target::Mouse(button) => {
                    let (down, up, vk) = match button {
                        MouseButton::Right => (
                            RI_MOUSE_RIGHT_BUTTON_DOWN,
                            RI_MOUSE_RIGHT_BUTTON_UP,
                            VK_RBUTTON,
                        ),
                        MouseButton::Middle => (
                            RI_MOUSE_MIDDLE_BUTTON_DOWN,
                            RI_MOUSE_MIDDLE_BUTTON_UP,
                            VK_MBUTTON,
                        ),
                        MouseButton::Back => {
                            (RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP, VK_XBUTTON1)
                        }
                        MouseButton::Forward => {
                            (RI_MOUSE_BUTTON_5_DOWN, RI_MOUSE_BUTTON_5_UP, VK_XBUTTON2)
                        }
                    };
                    // Les drapeaux tiennent sur 16 bits (`usButtonFlags`).
                    Self::Mouse {
                        down: down as u16,
                        up: up as u16,
                        vk,
                    }
                }
            },
        )
    }

    /// Usage Raw Input du périphérique à écouter : clavier (6) ou
    /// souris (2), page « pupitre générique ».
    pub(super) fn usage(&self) -> u16 {
        match self {
            Self::Keys(..) => USAGE_KEYBOARD,
            Self::Mouse { .. } => USAGE_MOUSE,
        }
    }

    /// Codes virtuels dont l'état réel se relit.
    pub(super) fn virtual_keys(&self) -> &[u16] {
        match self {
            Self::Keys(codes, _) => codes,
            Self::Mouse { vk, .. } => std::slice::from_ref(vk),
        }
    }

    /// Couche de la touche, qui fixe les modificateurs exigés d'un
    /// raccourci.
    pub(super) fn layer(&self) -> Layer {
        match self {
            Self::Keys(_, layer) => *layer,
            Self::Mouse { .. } => Layer::Base,
        }
    }
}

/// Code virtuel de la touche qui produit ce caractère sur la disposition
/// du clavier active, et sa couche (avec Maj ou non).
fn char_vk(single: char) -> Result<(u16, Layer), InputError> {
    let mut units = [0u16; 2];
    let [unit] = single.encode_utf16(&mut units) else {
        return Err(InputError::InvalidKey);
    };
    // SAFETY: simple lecture de la disposition du clavier.
    let scan = unsafe { VkKeyScanW(*unit) };
    // -1 : aucune touche ne produit ce caractère.
    u16::try_from(scan)
        .map(split_vk_scan)
        .map_err(|_| InputError::InvalidKey)
}

/// Saisie reçue, réduite à ce qui compte pour la décision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seen {
    Key { vk: u16, down: bool },
    Mouse { flags: u16 },
}

/// Effet d'une saisie sur la touche suivie.
pub(super) fn decide(target: &WinTarget, seen: Seen) -> Option<InputEvent> {
    match (target, seen) {
        (WinTarget::Keys(codes, _), Seen::Key { vk, down }) if codes.contains(&vk) => {
            Some(if down {
                InputEvent::Pressed
            } else {
                InputEvent::Released
            })
        }
        (WinTarget::Mouse { down, .. }, Seen::Mouse { flags }) if flags & down != 0 => {
            Some(InputEvent::Pressed)
        }
        (WinTarget::Mouse { up, .. }, Seen::Mouse { flags }) if flags & up != 0 => {
            Some(InputEvent::Released)
        }
        _ => None,
    }
}

/// Code virtuel du côté de la touche : Raw Input rapporte Maj, Ctrl et
/// Alt sans côté (`VK_SHIFT`…) ; le code de balayage (Maj droite : 0x36)
/// ou le préfixe E0 (Ctrl et Alt droits) le donnent.
pub(super) fn side_vk(vk: u16, make_code: u16, e0: bool) -> u16 {
    match (vk, e0) {
        (VK_SHIFT, _) if make_code == SCAN_RSHIFT => VK_RSHIFT,
        (VK_SHIFT, _) => VK_LSHIFT,
        (VK_CONTROL, true) => VK_RCONTROL,
        (VK_CONTROL, false) => VK_LCONTROL,
        (VK_MENU, true) => VK_RMENU,
        (VK_MENU, false) => VK_LMENU,
        _ => vk,
    }
}

/// Un relâchement ne compte pas tant qu'une autre touche de la cible
/// (l'autre côté du modificateur) est encore enfoncée.
pub(super) fn settle(event: InputEvent, others_down: bool) -> Option<InputEvent> {
    match event {
        InputEvent::Released if others_down => None,
        InputEvent::Pressed | InputEvent::Released => Some(event),
    }
}

/// Modificateurs tenus, d'après `down`, qui dit si un code virtuel est
/// enfoncé (n'importe quel côté compte).
pub(super) fn modifiers_from(down: impl Fn(u16) -> bool) -> Modifiers {
    Modifiers::from_keys(
        [
            (VK_CONTROL, ModifierKey::Control),
            (VK_MENU, ModifierKey::Alt),
            (VK_SHIFT, ModifierKey::Shift),
            (VK_LWIN, ModifierKey::Command),
            (VK_RWIN, ModifierKey::Command),
        ]
        .into_iter()
        .filter(|(code, _)| down(*code))
        .map(|(_, key)| key),
    )
}
