//! The keyboard, given back to GPUI's view (T202). A click in the player
//! gives it to the player, for its own keys; AppKit would then leave it
//! there, since GPUI's view does not ask for it at a click.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSEvent, NSEventMask, NSView};
use objc2_web_kit::WKWebView;

/// Gives the keyboard back at each click beside the player.
pub(super) struct Keyboard {
    /// The player and GPUI's view; neither is kept alive.
    player: Weak<WKWebView>,
    client: Weak<NSView>,
    /// The watch of the clicks, taken off on drop.
    monitor: Option<Retained<AnyObject>>,
}

impl Keyboard {
    pub(super) fn watch(player: &Retained<WKWebView>, client: &Retained<NSView>) -> Self {
        let views = (Weak::from_retained(player), Weak::from_retained(client));
        let clicks =
            NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
        let seen = RcBlock::new(move |event: NonNull<NSEvent>| {
            if let (Some(player), Some(client)) = (views.0.load(), views.1.load()) {
                // SAFETY: AppKit gives a live event, for the time of the call.
                let click = unsafe { event.as_ref() };
                if !lands_in(click, &player) {
                    give_back(&player, &client);
                }
            }
            event.as_ptr()
        });
        // SAFETY: the block returns the event it was given, a valid pointer;
        // a local monitor only sees the clicks of Disvoice, on the main
        // thread, and needs no permission.
        let monitor =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(clicks, &seen) };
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
