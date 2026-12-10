//! Translation of Windows input: what the listener watches and the effect of
//! each received input, testable without a keyboard.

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

/// Raw Input usage of the keyboard.
const USAGE_KEYBOARD: u16 = 0x06;
/// Raw Input usage of the mouse.
const USAGE_MOUSE: u16 = 0x02;
/// Virtual codes of the mouse buttons (`VK_RBUTTON`…).
const VK_RBUTTON: u16 = 0x02;
const VK_MBUTTON: u16 = 0x04;
const VK_XBUTTON1: u16 = 0x05;
const VK_XBUTTON2: u16 = 0x06;
/// Generic virtual codes of the modifiers, and of their sides.
const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_LSHIFT: u16 = 0xA0;
const VK_RSHIFT: u16 = 0xA1;
const VK_LCONTROL: u16 = 0xA2;
const VK_RCONTROL: u16 = 0xA3;
const VK_LMENU: u16 = 0xA4;
const VK_RMENU: u16 = 0xA5;
/// Virtual codes of the left and right Windows keys.
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;
/// Scan code of right Shift.
const SCAN_RSHIFT: u16 = 0x36;

/// What the listener watches, in Windows terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum WinTarget {
    /// Virtual codes of the key (two for the Windows key), and the
    /// layout layer that carries the chosen character (named
    /// key or modifier: no modifier).
    Keys(Vec<u16>, Layer),
    /// Mouse button: Raw Input press and release flags,
    /// and the button's virtual code to read its state again.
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
                    // The flags fit in 16 bits (`usButtonFlags`).
                    Self::Mouse {
                        down: down as u16,
                        up: up as u16,
                        vk,
                    }
                }
            },
        )
    }

    /// Raw Input usage of the device to listen to: keyboard (6) or
    /// mouse (2), "generic desktop" page.
    pub(super) fn usage(&self) -> u16 {
        match self {
            Self::Keys(..) => USAGE_KEYBOARD,
            Self::Mouse { .. } => USAGE_MOUSE,
        }
    }

    /// Virtual codes whose real state is read again.
    pub(super) fn virtual_keys(&self) -> &[u16] {
        match self {
            Self::Keys(codes, _) => codes,
            Self::Mouse { vk, .. } => std::slice::from_ref(vk),
        }
    }

    /// Layer of the key, which fixes the modifiers a
    /// shortcut requires.
    pub(super) fn layer(&self) -> Layer {
        match self {
            Self::Keys(_, layer) => *layer,
            Self::Mouse { .. } => Layer::Base,
        }
    }
}

/// Virtual code of the key that produces this character on the active
/// keyboard layout, and its layer (with Shift or not).
fn char_vk(single: char) -> Result<(u16, Layer), InputError> {
    let mut units = [0u16; 2];
    let [unit] = single.encode_utf16(&mut units) else {
        return Err(InputError::InvalidKey);
    };
    // SAFETY: simple read of the keyboard layout.
    let scan = unsafe { VkKeyScanW(*unit) };
    // -1: no key produces this character.
    u16::try_from(scan)
        .map(split_vk_scan)
        .map_err(|_| InputError::InvalidKey)
}

/// Received input, reduced to what matters for the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seen {
    Key { vk: u16, down: bool },
    Mouse { flags: u16 },
}

/// Effect of an input on the followed key.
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

/// Virtual code of the key's side: Raw Input reports Shift, Ctrl and
/// Alt without a side (`VK_SHIFT`…); the scan code (right Shift: 0x36)
/// or the E0 prefix (right Ctrl and Alt) give it.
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

/// A release does not count while another key of the target
/// (the other side of the modifier) is still pressed.
pub(super) fn settle(event: InputEvent, others_down: bool) -> Option<InputEvent> {
    match event {
        InputEvent::Released if others_down => None,
        InputEvent::Pressed | InputEvent::Released => Some(event),
    }
}

/// Held modifiers, according to `down`, which says whether a virtual code is
/// pressed (either side counts).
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
