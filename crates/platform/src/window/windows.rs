//! The `HWND` of GPUI's window (T116): hidden or minimized as
//! [`HIDING`](super::HIDING) says, brought back in front.

use std::ffi::c_void;

use raw_window_handle::RawWindowHandle;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
};

use super::{HIDING, Hiding};

pub(super) struct Native {
    window: HWND,
}

impl Native {
    pub(super) fn of(handle: RawWindowHandle) -> Option<Self> {
        let RawWindowHandle::Win32(handle) = handle else {
            return None;
        };
        Some(Self {
            window: HWND(handle.hwnd.get() as *mut c_void),
        })
    }

    /// The window's handle as a number, for the badge's thread.
    pub(super) fn id(&self) -> isize {
        self.window.0 as isize
    }

    pub(super) fn hide(&self) {
        let command = match HIDING {
            Hiding::Hide => SW_HIDE,
            Hiding::Minimize => SW_MINIMIZE,
        };
        // SAFETY: GPUI's window, alive while the client runs; called on
        // its thread.
        let _ = unsafe { ShowWindow(self.window, command) };
    }

    pub(super) fn reopen(&self) {
        // SAFETY: GPUI's window, alive while the client runs; called on
        // its thread.
        unsafe {
            let command = if IsIconic(self.window).as_bool() {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            let _ = ShowWindow(self.window, command);
            let _ = SetForegroundWindow(self.window);
        }
    }
}
