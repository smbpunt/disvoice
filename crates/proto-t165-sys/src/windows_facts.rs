//! What the system says of one of our windows (T165 (g)): screen, full
//! screen, minimised, visible, in the foreground.

/// `NSView` pointer (macOS) or `HWND` (Windows), as GPUI gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle(pub isize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw {
    pub screen: u64,
    pub fullscreen: bool,
    pub minimized: bool,
    /// macOS: `occlusionState` contains `Visible`. Windows: shown and not
    /// minimised, which says nothing of what covers it.
    pub visible: bool,
    /// In the foreground, with the keyboard.
    pub active: bool,
    /// macOS: on the space shown now. Windows: nothing covers it entirely,
    /// guessed from the order of the windows.
    pub extra: String,
}

pub use imp::{listen, raise, read, separate_spaces};

#[cfg(target_os = "macos")]
mod imp {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSScreen, NSView, NSWindow, NSWindowDidBecomeKeyNotification,
        NSWindowDidChangeOcclusionStateNotification, NSWindowDidChangeScreenNotification,
        NSWindowDidEnterFullScreenNotification, NSWindowDidExitFullScreenNotification,
        NSWindowOcclusionState, NSWindowStyleMask, NSWindowWillEnterFullScreenNotification,
        NSWindowWillExitFullScreenNotification,
    };
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSNumber, NSString};

    use super::{Handle, Raw};

    /// On the main thread, `handle` being a live view.
    pub fn read(handle: Handle) -> Option<Raw> {
        MainThreadMarker::new()?;
        // SAFETY: live `NSView` given by GPUI, read on the main thread.
        let view = unsafe { (handle.0 as *const NSView).as_ref() }?;
        let window = view.window()?;
        Some(Raw {
            screen: window.screen().map_or(0, |screen| screen_number(&screen)),
            fullscreen: window.styleMask().contains(NSWindowStyleMask::FullScreen),
            minimized: window.isMiniaturized(),
            visible: window.occlusionState().contains(NSWindowOcclusionState::Visible),
            active: window.isKeyWindow(),
            extra: format!("onActiveSpace={}", window.isOnActiveSpace()),
        })
    }

    /// Above the windows of the other applications, without taking the
    /// keyboard.
    pub fn raise(handle: Handle) {
        // SAFETY: live `NSView` given by GPUI, on the main thread.
        let view = unsafe { (handle.0 as *const NSView).as_ref() };
        if let Some(window) = view.and_then(|view| view.window()) {
            window.orderFrontRegardless();
        }
    }

    fn screen_number(screen: &NSScreen) -> u64 {
        let key = NSString::from_str("NSScreenNumber");
        screen
            .deviceDescription()
            .objectForKey(&key)
            .and_then(|value| value.downcast::<NSNumber>().ok())
            .map_or(0, |number| number.as_u64())
    }

    /// "Les écrans disposent d'espaces distincts" (system setting).
    pub fn separate_spaces() -> bool {
        MainThreadMarker::new().is_some_and(NSScreen::screensHaveSeparateSpaces)
    }

    /// Tells every change of any window of the process: name of the event,
    /// number of the window. Never stops listening.
    pub fn listen(tell: impl Fn(&'static str, isize) + 'static) {
        let tell = std::rc::Rc::new(tell);
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: constants of AppKit.
        let names = unsafe {
            [
                ("willEnterFullScreen", NSWindowWillEnterFullScreenNotification),
                ("didEnterFullScreen", NSWindowDidEnterFullScreenNotification),
                ("willExitFullScreen", NSWindowWillExitFullScreenNotification),
                ("didExitFullScreen", NSWindowDidExitFullScreenNotification),
                ("occlusion", NSWindowDidChangeOcclusionStateNotification),
                ("becameKey", NSWindowDidBecomeKeyNotification),
                ("changedScreen", NSWindowDidChangeScreenNotification),
            ]
        };
        for (label, name) in names {
            let tell = std::rc::Rc::clone(&tell);
            let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
                // SAFETY: notification lent during the call.
                let object = unsafe { notification.as_ref() }.object();
                let window = object.and_then(|object| object.downcast::<NSWindow>().ok());
                tell(label, window.map_or(0, |window| window.windowNumber()));
            });
            // SAFETY: window notifications are posted on the main thread, the
            // one that listens.
            let observer = unsafe {
                center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
            };
            // Kept for the whole life of the program.
            std::mem::forget(observer);
        }
    }
}

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GW_HWNDPREV, GWL_STYLE, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect,
        IsIconic, IsWindow, IsWindowVisible, WS_CAPTION,
    };

    use super::{Handle, Raw};

    pub fn read(handle: Handle) -> Option<Raw> {
        let window = HWND(handle.0 as *mut _);
        // SAFETY: calls that only read, on a handle checked first; a window
        // closed meanwhile makes them fail.
        unsafe {
            if !IsWindow(Some(window)).as_bool() {
                return None;
            }
            let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..MONITORINFO::default()
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let mut rect = RECT::default();
            let _ = GetWindowRect(window, &mut rect);
            let caption = GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_CAPTION.0;
            let covering = covering(window, rect);
            Some(Raw {
                screen: monitor.0 as u64,
                fullscreen: rect == info.rcMonitor && caption != WS_CAPTION.0,
                minimized: IsIconic(window).as_bool(),
                visible: IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool(),
                active: GetForegroundWindow() == window,
                extra: format!("fenetres_qui_couvrent={covering}"),
            })
        }
    }

    /// Visible windows above `window` that cover it entirely, whoever owns
    /// them. A transparent overlay counts as well: a clue, not a proof.
    fn covering(window: HWND, rect: RECT) -> usize {
        let mut count = 0;
        let mut above = window;
        // SAFETY: walks up the order of the windows; each handle is only
        // read, a stale one ends the walk.
        unsafe {
            while let Ok(next) = GetWindow(above, GW_HWNDPREV) {
                above = next;
                let mut other = RECT::default();
                let read = GetWindowRect(above, &mut other).is_ok();
                if read
                    && IsWindowVisible(above).as_bool()
                    && !IsIconic(above).as_bool()
                    && other.left <= rect.left
                    && other.top <= rect.top
                    && other.right >= rect.right
                    && other.bottom >= rect.bottom
                {
                    count += 1;
                }
            }
        }
        count
    }

    /// No spaces here.
    pub fn separate_spaces() -> bool {
        true
    }

    pub fn raise(_: Handle) {}

    /// Windows: the program polls instead.
    pub fn listen(_: impl Fn(&'static str, isize) + 'static) {}
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::{Handle, Raw};
    pub fn read(_: Handle) -> Option<Raw> {
        None
    }
    pub fn separate_spaces() -> bool {
        true
    }
    pub fn raise(_: Handle) {}
    pub fn listen(_: impl Fn(&'static str, isize) + 'static) {}
}
