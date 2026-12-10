//! Window moved by the client's own title bar (F228), macOS only: GPUI
//! 0.2.2 cannot start a window move there. Windows has its drag areas in
//! GPUI; other systems keep their native title bar.
//!
//! Two steps: the mouse-down handler [`WindowDrag::capture`]s the press,
//! then the caller runs [`WindowDrag::perform`] later, from the main
//! queue. `performWindowDragWithEvent:` runs a nested tracking loop until
//! the button is released, and that loop serves the main queue: run inside
//! GPUI's event dispatch, while the app is borrowed, the first GPUI task
//! woken during the drag would borrow it again and panic.

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadMarker, msg_send};

/// `NSEventTypeLeftMouseDown`.
const LEFT_MOUSE_DOWN: usize = 1;

/// A left mouse-down kept to start a window move with, and the window
/// that received it. Neither `Send` nor `Sync`: it stays on the main
/// thread.
pub struct WindowDrag {
    event: Retained<AnyObject>,
    window: Retained<AnyObject>,
}

impl WindowDrag {
    /// The left mouse-down being handled (`[NSApp currentEvent]`) and its
    /// window, kept. `None` off the main thread, without a current event,
    /// if it is not a left mouse-down, or without a window.
    pub fn capture() -> Option<Self> {
        MainThreadMarker::new()?;
        let application = AnyClass::get(c"NSApplication")?;
        // SAFETY: main thread (checked above); `sharedApplication` takes
        // no argument and returns the shared application, or nil.
        let app: *mut AnyObject = unsafe { msg_send![application, sharedApplication] };
        if app.is_null() {
            return None;
        }
        // SAFETY: `app` is a non-nil `NSApplication`; `currentEvent`
        // returns the event being dispatched, or nil.
        let event: *mut AnyObject = unsafe { msg_send![app, currentEvent] };
        // SAFETY: `event` is nil or a valid `NSEvent`, kept alive by
        // AppKit during this dispatch; retaining it keeps it afterwards.
        let event = unsafe { Retained::retain(event) }?;
        // SAFETY: `event` is a valid `NSEvent`; `type` returns its
        // `NSEventType`, an `NSUInteger`.
        let kind: usize = unsafe { msg_send![&*event, type] };
        if kind != LEFT_MOUSE_DOWN {
            return None;
        }
        // SAFETY: `event` is a valid `NSEvent`; `window` returns the
        // window it was sent to, or nil.
        let window: *mut AnyObject = unsafe { msg_send![&*event, window] };
        // SAFETY: `window` is nil or a valid `NSWindow`; retained so that
        // it outlives a close before the move starts.
        let window = unsafe { Retained::retain(window) }?;
        Some(Self { event, window })
    }

    /// Starts the native window move from the kept press. To be run from
    /// the main queue, outside any event dispatch (see the module): it
    /// returns when the button is released, at once if it already is.
    pub fn perform(self) {
        if MainThreadMarker::new().is_none() {
            return;
        }
        // SAFETY: main thread (checked above); `window` is a valid
        // `NSWindow` and `event` the left mouse-down it received, as
        // `performWindowDragWithEvent:` expects (macOS 10.11 and later).
        let () = unsafe { msg_send![&*self.window, performWindowDragWithEvent: &*self.event] };
    }
}
