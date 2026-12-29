//! The `HWND` of GPUI's window (T116): hidden or minimized as
//! [`HIDING`](super::HIDING) says, brought back in front; and what the system
//! says of it (T177).

use std::ffi::c_void;

use disvoice_client_core::desktop::{ScreenSpaces, WindowArea, WindowFacts, WindowPresence};
use disvoice_client_core::player::PointerSeen;
use raw_window_handle::RawWindowHandle;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow, ScreenToClient};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_STYLE, GetClientRect, GetCursorPos, GetWindowLongW, IsIconic, IsWindowVisible,
    SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindow,
    USER_DEFAULT_SCREEN_DPI, WS_THICKFRAME,
};
use windows::core::BOOL;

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

    pub(super) fn set_dark_frame(&self, dark: bool) {
        let dark = BOOL::from(dark);
        // SAFETY: GPUI's window, called on its thread; the attribute is read
        // from a `BOOL`, whose size is given. A window already gone is refused.
        let set = unsafe {
            DwmSetWindowAttribute(
                self.window,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                size_of::<BOOL>() as u32,
            )
        };
        if let Err(error) = set {
            tracing::debug!("title bar left as it is: {error}");
        }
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

    /// `None` on the secure desktop (Ctrl+Alt+Del, a locked session), where
    /// Windows does not say.
    pub(super) fn pointer(&self) -> Option<PointerSeen> {
        let mut on_screens = POINT::default();
        // SAFETY: writes in a local value, alive during the call.
        unsafe { GetCursorPos(&mut on_screens) }.ok()?;
        let (mut at, mut room) = (on_screens, RECT::default());
        // SAFETY: conversions and readings of GPUI's window, in local values
        // alive during the calls; they accept any handle, and say so for a
        // window already gone.
        let (converted, measured, dpi) = unsafe {
            (
                ScreenToClient(self.window, &mut at).as_bool(),
                GetClientRect(self.window, &mut room).is_ok(),
                GetDpiForWindow(self.window),
            )
        };
        if !converted || !measured || dpi == 0 {
            return None;
        }
        Some(PointerSeen {
            on_screens: (f64::from(on_screens.x), f64::from(on_screens.y)),
            in_window: in_points((at.x, at.y), (room.right, room.bottom), dpi),
        })
    }

    /// `stack`: every top-level window, the front one first.
    fn facts(&self, stack: &[isize]) -> WindowFacts {
        // SAFETY: reads that accept any handle, even that of a window just
        // closed: they then say "not visible".
        let (reduced, monitor) = unsafe {
            let reduced =
                IsIconic(self.window).as_bool() || !IsWindowVisible(self.window).as_bool();
            let monitor = MonitorFromWindow(self.window, MONITOR_DEFAULTTONULL);
            (reduced, monitor)
        };
        let presence = if reduced {
            WindowPresence::Reduced
        } else if cloaked(self.window) {
            WindowPresence::OutOfSight
        } else {
            WindowPresence::InSight
        };
        // A window missing from the list is just closing: under the rest.
        let rank = stack.iter().position(|window| *window == self.id());
        let rank = rank.unwrap_or(stack.len());
        WindowFacts {
            presence,
            fullscreen: frameless(self.window),
            screen: (!monitor.is_invalid()).then_some(monitor.0 as usize as u64),
            depth: Some(rank),
            area: frame(self.window).map(|frame| WindowArea {
                rank,
                left: frame.left,
                start: frame.top,
                width: frame.right.saturating_sub(frame.left),
                height: frame.bottom.saturating_sub(frame.top),
            }),
        }
    }
}

/// A place of the client area of a window, in points, as GPUI counts them;
/// `None` out of it.
fn in_points((x, y): (i32, i32), (width, height): (i32, i32), dpi: u32) -> Option<(f32, f32)> {
    let scale = dpi as f32 / USER_DEFAULT_SCREEN_DPI as f32;
    let inside = (0..width).contains(&x) && (0..height).contains(&y);
    inside.then(|| (x as f32 / scale, y as f32 / scale))
}

/// What the system says of these windows; a fullscreen never leaves its
/// screen.
pub(super) fn read(windows: &[&Native]) -> (Vec<WindowFacts>, ScreenSpaces) {
    let stack = stack();
    let facts = windows.iter().map(|window| window.facts(&stack)).collect();
    (facts, ScreenSpaces::Separate)
}

/// Top-level windows in their stacking order: an activation brings a window in
/// front, so it is the order of the last activations.
fn stack() -> Vec<isize> {
    let mut stack: Vec<isize> = Vec::new();
    // SAFETY: the callback only receives this pointer, valid during the whole
    // synchronous call.
    let _ = unsafe { EnumWindows(Some(on_window), LPARAM((&raw mut stack) as isize)) };
    stack
}

/// `EnumWindows` callback.
unsafe extern "system" fn on_window(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `&mut Vec<isize>` of `stack()`, alive and not
    // shared during the enumeration.
    let stack = unsafe { &mut *(data.0 as *mut Vec<isize>) };
    stack.push(window.0 as isize);
    true.into()
}

/// On another virtual desktop?
fn cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: read in a local value of the size given.
    let read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    read.is_ok() && cloaked != 0
}

/// What is drawn of a window, in pixels, without the invisible edges by which
/// it is resized: two windows side by side would overlap by them.
fn frame(window: HWND) -> Option<RECT> {
    let mut frame = RECT::default();
    // SAFETY: read in a local value of the size given.
    let read = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut frame).cast(),
            size_of::<RECT>() as u32,
        )
    };
    read.is_ok().then_some(frame)
}

/// In fullscreen: without the frame that every window of the client has
/// otherwise, even maximized. Its size does not say it: GPUI leaves it as it is
/// when the window goes to a larger screen.
fn frameless(window: HWND) -> bool {
    // SAFETY: a read that accepts any handle.
    let style = unsafe { GetWindowLongW(window, GWL_STYLE) } as u32;
    style & WS_THICKFRAME.0 == 0
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::w;

    use super::*;

    /// F528: read for a window there, without moving it; nothing for one
    /// already gone.
    #[test]
    fn the_mouse_is_read_for_a_window() {
        // SAFETY: a window of a class of the system, of this thread, destroyed
        // below.
        let window = unsafe {
            let (style, look) = (WINDOW_EX_STYLE(0), WS_OVERLAPPEDWINDOW);
            let (class, title) = (w!("STATIC"), w!("Disvoice"));
            CreateWindowExW(
                style, class, title, look, 0, 0, 300, 200, None, None, None, None,
            )
        };
        let native = Native {
            window: window.unwrap(),
        };
        assert!(native.pointer().is_some());
        // SAFETY: the window created above, by its thread.
        unsafe { DestroyWindow(native.window) }.unwrap();
        assert_eq!(native.pointer(), None);
    }

    /// F528: at 150 %, the mouse is where GPUI lays the bar.
    #[test]
    fn a_place_in_pixels_is_given_in_points() {
        let screen = (2560, 1440);
        assert_eq!(in_points((300, 1350), screen, 96), Some((300.0, 1350.0)));
        assert_eq!(in_points((300, 1350), screen, 144), Some((200.0, 900.0)));
        for out in [(-1, 10), (2560, 10), (10, 1440)] {
            assert_eq!(in_points(out, screen, 144), None, "{out:?}");
        }
    }
}
