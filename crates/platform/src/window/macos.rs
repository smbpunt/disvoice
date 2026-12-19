//! The `NSWindow` behind GPUI's view (T116).

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWindow};
use raw_window_handle::RawWindowHandle;

pub(super) struct Native {
    window: Retained<NSWindow>,
}

impl Native {
    /// The window of GPUI's `NSView`, on the main thread.
    pub(super) fn of(handle: RawWindowHandle) -> Option<Self> {
        MainThreadMarker::new()?;
        let RawWindowHandle::AppKit(handle) = handle else {
            return None;
        };
        // SAFETY: GPUI gives the `NSView` it draws into, alive as long as
        // its window, and we are on the main thread (checked above).
        let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        Some(Self {
            window: view.window()?,
        })
    }

    pub(super) fn hide(&self) {
        self.window.orderOut(None);
    }

    pub(super) fn reopen(&self) {
        self.window.makeKeyAndOrderFront(None);
    }
}
