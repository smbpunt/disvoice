//! Window moved by the client's own title bar (F228), macOS only: GPUI
//! 0.2.2 cannot start a window move there. Windows has its drag areas in
//! GPUI; other systems keep their native title bar.

use objc2::runtime::{AnyClass, AnyObject};
use objc2::{MainThreadMarker, msg_send};

/// `NSEventTypeLeftMouseDown`.
const LEFT_MOUSE_DOWN: usize = 1;

/// Starts a native window move from the left mouse-down being handled
/// (`[window performWindowDragWithEvent:[NSApp currentEvent]]`), on the
/// window that received it. Called from a mouse-down handler on the main
/// thread; anywhere else, or without a current left mouse-down, nothing
/// happens.
pub fn drag_window_with_current_event() {
    if MainThreadMarker::new().is_none() {
        return;
    }
    let Some(application) = AnyClass::get(c"NSApplication") else {
        return;
    };
    // SAFETY: main thread (checked above); `sharedApplication` takes no
    // argument and returns the shared application, or nil.
    let app: *mut AnyObject = unsafe { msg_send![application, sharedApplication] };
    if app.is_null() {
        return;
    }
    // SAFETY: `app` is a non-nil `NSApplication`; `currentEvent` returns
    // the event being dispatched, or nil, owned by AppKit for the time of
    // this dispatch.
    let event: *mut AnyObject = unsafe { msg_send![app, currentEvent] };
    if event.is_null() {
        return;
    }
    // SAFETY: `event` is a non-nil `NSEvent`; `type` returns its
    // `NSEventType`, an `NSUInteger`.
    let kind: usize = unsafe { msg_send![event, type] };
    if kind != LEFT_MOUSE_DOWN {
        return;
    }
    // SAFETY: `event` is a non-nil `NSEvent`; `window` returns the window
    // it was sent to, or nil.
    let window: *mut AnyObject = unsafe { msg_send![event, window] };
    if window.is_null() {
        return;
    }
    // SAFETY: `window` is a non-nil `NSWindow` and `event` the left
    // mouse-down it received, as `performWindowDragWithEvent:` expects
    // (macOS 10.11 and later). GPUI drops its window lock before calling
    // the handler, so window notifications sent during the drag do not
    // block; GPUI logs and skips them while the app is busy.
    let () = unsafe { msg_send![window, performWindowDragWithEvent: event] };
}
