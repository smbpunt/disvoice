//! The messages of the notification area's icon, version 4
//! (`NOTIFYICON_VERSION_4`): the event in the low word of `lParam`, the
//! anchor of the menu in `wParam` (x in its low word, y in its high word,
//! both signed: a screen left of or above the main one has negative
//! coordinates). Pure, so that it is tested on every system.

/// `NIN_SELECT` (`WM_USER`): left click on the icon.
pub(crate) const NIN_SELECT: u32 = 0x0400;
/// `NIN_KEYSELECT`: Enter or space on the icon.
pub(crate) const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
/// `WM_CONTEXTMENU`: right click, or the menu key, on the icon.
pub(crate) const WM_CONTEXTMENU: u32 = 0x007B;
/// `NIN_BALLOONUSERCLICK`: click on the icon's balloon (F346).
pub(crate) const NIN_BALLOONUSERCLICK: u32 = NIN_SELECT | 5;

/// What a message of the icon asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IconEvent {
    /// The window comes back (F353).
    Open,
    /// The menu, anchored at this point of the screen (F352): the pointer
    /// for a click, the icon for the keyboard.
    Menu { x: i32, y: i32 },
    /// A click on the last balloon (F346).
    BalloonClicked,
    /// Anything else (pointer moves, balloons shown or gone).
    Other,
}

/// What the icon's message `(wparam, lparam)` asks for.
pub(crate) fn decode(wparam: usize, lparam: isize) -> IconEvent {
    match low_word(lparam as usize) {
        NIN_SELECT | NIN_KEYSELECT => IconEvent::Open,
        NIN_BALLOONUSERCLICK => IconEvent::BalloonClicked,
        WM_CONTEXTMENU => IconEvent::Menu {
            x: signed(low_word(wparam)),
            y: signed(low_word(wparam >> 16)),
        },
        _ => IconEvent::Other,
    }
}

fn low_word(value: usize) -> u32 {
    (value & 0xFFFF) as u32
}

/// A 16-bit word read as signed, as `GET_X_LPARAM` does.
fn signed(word: u32) -> i32 {
    i32::from(word as u16 as i16)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Packs `(low, high)` as Windows does in a 16-bit pair.
    fn pair(low: i16, high: i16) -> usize {
        (low as u16 as usize) | ((high as u16 as usize) << 16)
    }

    /// F353: a click or Enter on the icon, whatever the icon's number in
    /// the high word.
    #[test]
    fn a_click_or_enter_opens_the_window() {
        let icon = 1 << 16;
        assert_eq!(decode(0, (NIN_SELECT as isize) | icon), IconEvent::Open);
        assert_eq!(decode(0, (NIN_KEYSELECT as isize) | icon), IconEvent::Open);
        assert_eq!(decode(0, 0x0200 | icon), IconEvent::Other);
    }

    /// F346: a click on the balloon gives back its notification; a
    /// balloon shown or gone gives nothing.
    #[test]
    fn a_click_on_the_balloon_is_told() {
        let icon = 1 << 16;
        assert_eq!(decode(0, 0x0405 | icon), IconEvent::BalloonClicked);
        assert_eq!(decode(0, 0x0402 | icon), IconEvent::Other);
    }

    /// F352: the menu at the anchor given in `wParam`, negative on a screen
    /// left of or above the main one.
    #[test]
    fn the_menu_opens_at_the_anchor_given() {
        let menu = WM_CONTEXTMENU as isize | (1 << 16);
        assert_eq!(
            decode(pair(1820, 1060), menu),
            IconEvent::Menu { x: 1820, y: 1060 }
        );
        assert_eq!(
            decode(pair(-1600, -20), menu),
            IconEvent::Menu { x: -1600, y: -20 }
        );
    }
}
