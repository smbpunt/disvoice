//! The icon's menu (F352): built from the last one set at each opening,
//! popped up at the anchor the system gives (the pointer, or the icon for
//! the keyboard); the chosen entry is sent once it closes.

use disvoice_client_core::desktop::{TrayAction, TrayEvent, TrayMenu};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, HMENU, MF_CHECKED, MF_GRAYED, MF_SEPARATOR,
    MF_STRING, PostMessageW, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu, WM_NULL,
};
use windows::core::PCWSTR;

use super::window::{send, with_state};

/// The menu at `(x, y)`, in screen coordinates.
pub(super) fn pop(window: HWND, x: i32, y: i32) {
    let Some((menu, actions)) = with_state(window, |state| build(&state.menu)).flatten() else {
        return;
    };
    // SAFETY: `menu` was built above and is destroyed here; `window` is
    // ours, on its thread, and no state is borrowed across the modal loop.
    // The window goes to the foreground so that the menu closes when
    // clicked away, and `WM_NULL` follows as the documentation asks.
    let chosen = unsafe {
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_NONOTIFY;
        let chosen = TrackPopupMenu(menu, flags, x, y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        chosen.0
    };
    let action = usize::try_from(chosen)
        .ok()
        .and_then(|id| id.checked_sub(1))
        .and_then(|index| actions.get(index).copied());
    if let Some(action) = action {
        send(window, TrayEvent::Action(action));
    }
}

/// The menu of `entries`, each identified by its rank plus one (0 is
/// "nothing chosen").
fn build(entries: &TrayMenu) -> Option<(HMENU, Vec<TrayAction>)> {
    // SAFETY: a new empty menu, destroyed by the caller.
    let menu = unsafe { CreatePopupMenu() }.ok()?;
    let mut actions = Vec::new();
    for (index, group) in entries.groups.iter().enumerate() {
        if index > 0 {
            // SAFETY: `menu` is the menu created above.
            let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
        }
        for entry in group {
            actions.push(entry.action);
            let mut flags = MF_STRING;
            if entry.checked {
                flags |= MF_CHECKED;
            }
            if !entry.enabled {
                flags |= MF_GRAYED;
            }
            let label: Vec<u16> = entry.label.encode_utf16().chain(Some(0)).collect();
            // SAFETY: `menu` is the menu created above; `label` is
            // null-terminated and lives until the call returns (the menu
            // copies it).
            let _ = unsafe { AppendMenuW(menu, flags, actions.len(), PCWSTR(label.as_ptr())) };
        }
    }
    Some((menu, actions))
}
