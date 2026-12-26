//! The keyboard, given back to GPUI's view (T202). A click in the player
//! gives it to the player, for its own keys; AppKit would then leave it
//! there, since GPUI's view does not ask for it at a click. Escape gives it back
//! too, before AppKit delivers it: GPUI gets it once and leaves fullscreen
//! (F535), the page never sees it.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSView};
use objc2_web_kit::WKWebView;

/// The Escape key, on every keyboard.
const ESCAPE: u16 = 53;

/// Gives the keyboard back at each click beside the player, and at Escape.
pub(super) struct Keyboard {
    /// The player and GPUI's view; neither is kept alive.
    player: Weak<WKWebView>,
    client: Weak<NSView>,
    /// The watch of the clicks and of the keys, taken off on drop.
    monitor: Option<Retained<AnyObject>>,
}

impl Keyboard {
    pub(super) fn watch(player: &Retained<WKWebView>, client: &Retained<NSView>) -> Self {
        let views = (Weak::from_retained(player), Weak::from_retained(client));
        let watched = NSEventMask::LeftMouseDown
            | NSEventMask::RightMouseDown
            | NSEventMask::OtherMouseDown
            | NSEventMask::KeyDown;
        let seen = RcBlock::new(move |event: NonNull<NSEvent>| {
            if let (Some(player), Some(client)) = (views.0.load(), views.1.load()) {
                // SAFETY: AppKit gives a live event, for the time of the call.
                let event = unsafe { event.as_ref() };
                let ours = if event.r#type() == NSEventType::KeyDown {
                    is_escape(event.keyCode(), event.modifierFlags())
                } else {
                    !lands_in(event, &player)
                };
                if ours {
                    give_back(&player, &client);
                }
                // Held, Escape acts once: it would leave fullscreen, then
                // close what is open behind.
                if ours && event.r#type() == NSEventType::KeyDown && event.isARepeat() {
                    return std::ptr::null_mut();
                }
            }
            event.as_ptr()
        });
        // SAFETY: the block returns the event it was given, a valid pointer,
        // or null to stop it there;
        // a local monitor only sees the events of Disvoice, on the main
        // thread, and needs no permission.
        let monitor =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(watched, &seen) };
        Self {
            player: Weak::from_retained(player),
            client: Weak::from_retained(client),
            monitor,
        }
    }

    /// Now, if the player has it.
    pub(super) fn give_back(&self) {
        if let (Some(player), Some(client)) = (self.player.load(), self.client.load()) {
            give_back(&player, &client);
        }
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        if let Some(monitor) = self.monitor.take() {
            // SAFETY: the monitor AppKit gave us, taken off once.
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
    }
}

/// Escape alone: with another key, it is a shortcut of the system.
fn is_escape(key: u16, held: NSEventModifierFlags) -> bool {
    let shortcut = NSEventModifierFlags::Command
        | NSEventModifierFlags::Control
        | NSEventModifierFlags::Option
        | NSEventModifierFlags::Shift;
    key == ESCAPE && !held.intersects(shortcut)
}

/// Is this click in the player? Nothing is ever laid over it (F532).
fn lands_in(click: &NSEvent, player: &WKWebView) -> bool {
    let window = player.window();
    if window.is_none_or(|window| window.windowNumber() != click.windowNumber()) {
        return false;
    }
    let at = player.convertPoint_fromView(click.locationInWindow(), None);
    let bounds = player.bounds();
    (0.0..bounds.size.width).contains(&at.x) && (0.0..bounds.size.height).contains(&at.y)
}

fn give_back(player: &WKWebView, client: &NSView) {
    let Some(window) = player.window() else {
        return;
    };
    let holder = window.firstResponder();
    let holder = holder.and_then(|holder| holder.downcast::<NSView>().ok());
    // The web view gives it to a view of its own inside it.
    if holder.is_some_and(|holder| holder.isDescendantOf(player)) {
        window.makeFirstResponder(Some(client));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F535: Escape goes to GPUI, every other key stays in the player.
    #[test]
    fn only_escape_alone_leaves_the_player() {
        let none = NSEventModifierFlags::empty();
        assert!(is_escape(ESCAPE, none));
        // Caps lock is not a key held.
        assert!(is_escape(ESCAPE, NSEventModifierFlags::CapsLock));
        for held in [
            NSEventModifierFlags::Command,
            NSEventModifierFlags::Option,
            NSEventModifierFlags::Control,
            NSEventModifierFlags::Shift,
        ] {
            assert!(!is_escape(ESCAPE, held));
        }
        // Space, then the arrows: those of YouTube.
        for key in [49, 123, 124, 125, 126] {
            assert!(!is_escape(key, none), "{key}");
        }
    }
}
