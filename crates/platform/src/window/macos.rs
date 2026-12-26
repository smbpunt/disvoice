//! The `NSWindow` behind GPUI's view (T116), and what AppKit says of it
//! (T177).

use disvoice_client_core::desktop::{ScreenSpaces, WindowArea, WindowFacts, WindowPresence};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameDarkAqua, NSApplication,
    NSScreen, NSView, NSWindow, NSWindowOcclusionState, NSWindowStyleMask,
};
use objc2_foundation::{NSNumber, NSString};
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

    pub(super) fn set_dark_frame(&self, dark: bool) {
        let appearance = if dark {
            // SAFETY: a constant string of AppKit, there since macOS 10.14.
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua })
        } else {
            None
        };
        self.window.setAppearance(appearance.as_deref());
    }

    /// `hidden`: is the whole application hidden (Cmd+H)? `stack`: the windows
    /// of Disvoice, the front one first.
    fn facts(&self, hidden: bool, stack: &[Retained<NSWindow>]) -> WindowFacts {
        let window = &self.window;
        let style = window.styleMask();
        let in_sight = NSWindowOcclusionState::Visible;
        // `isVisible` says "ordered in", whatever is over it or its space.
        let presence = if hidden || window.isMiniaturized() || !window.isVisible() {
            WindowPresence::Reduced
        } else if window.occlusionState().contains(in_sight) {
            WindowPresence::InSight
        } else {
            WindowPresence::OutOfSight
        };
        WindowFacts {
            presence,
            fullscreen: style.contains(NSWindowStyleMask::FullScreen),
            screen: window.screen().as_deref().and_then(number),
            // AppKit says itself what is hidden.
            depth: None,
            area: self.area(stack),
        }
    }

    /// `None` for a window that is not on screen.
    fn area(&self, stack: &[Retained<NSWindow>]) -> Option<WindowArea> {
        let rank = stack.iter().position(|window| *window == self.window)?;
        let frame = self.window.frame();
        // Whole points are enough; `as` cuts what does not fit in an i32.
        let whole = |value: f64| value.round() as i32;
        Some(WindowArea {
            rank,
            left: whole(frame.origin.x),
            start: whole(frame.origin.y),
            width: whole(frame.size.width),
            height: whole(frame.size.height),
        })
    }
}

/// What AppKit says of these windows, and whether a fullscreen leaves the
/// other screens alone; `None` off the main thread, or while the screen is
/// locked or asleep: every window is then out of sight, a fullscreen no longer
/// seems to cover anything, and what it hides would be heard again.
pub(super) fn read(windows: &[&Native]) -> Option<(Vec<WindowFacts>, ScreenSpaces)> {
    let main_thread = MainThreadMarker::new()?;
    let application = NSApplication::sharedApplication(main_thread);
    let (hidden, stack) = (application.isHidden(), application.orderedWindows());
    let stack = stack.to_vec();
    let facts = windows.iter().map(|window| window.facts(hidden, &stack));
    let facts: Vec<_> = facts.collect();
    let mut seen = facts.iter().map(|facts| facts.presence);
    if !seen.any(|presence| presence == WindowPresence::InSight) && crate::idle::screen_off() {
        return None;
    }
    let spaces = if NSScreen::screensHaveSeparateSpaces(main_thread) {
        ScreenSpaces::Separate
    } else {
        ScreenSpaces::Shared
    };
    Some((facts, spaces))
}

/// `CGDirectDisplayID` of a screen: AppKit may give another `NSScreen` for the
/// same one at each call.
fn number(screen: &NSScreen) -> Option<u64> {
    let key = NSString::from_str("NSScreenNumber");
    let number = screen.deviceDescription().objectForKey(&key)?;
    let number = number.downcast::<NSNumber>().ok()?;
    Some(u64::from(number.as_u32()))
}
