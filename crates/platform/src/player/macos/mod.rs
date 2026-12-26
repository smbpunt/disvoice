//! The player on macOS: a `WKWebView` laid over GPUI's view, in the same
//! window, alone in its own rectangle.
//!
//! - [`delegate`]: what the web view asks of us; all but our page and the
//!   player of YouTube is refused.
//! - [`keyboard`]: the keyboard given back to GPUI's view.
//!
//! The web view is part of the system: nothing to install, always there. Its
//! session is in memory only. Its page and network processes end with it;
//! WebKit keeps one graphics process, about 25 MB, for the next one (T202).

mod delegate;
mod keyboard;

use block2::DynBlock;
use disvoice_client_core::player::{
    PlayerControls, PlayerError, PlayerEvents, PlayerFrame, PlayerHost, PlayerOrder, PlayerSetup,
    PlayerShown, PlayerSurface,
};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly as _};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSView};
use objc2_foundation::{NSError, NSPoint, NSRect, NSSize, NSString, NSURL};
use objc2_web_kit::{
    WKAudiovisualMediaTypes, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::address::PAGE_ADDRESS;
use super::link::PageLink;
use super::{PAGE, script};
use delegate::{CHANNEL, Delegate};
use keyboard::Keyboard;

/// The web component of macOS.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemPlayerHost;

/// A player, laid in its window until it is dropped.
pub struct SystemPlayer {
    web: Retained<WKWebView>,
    /// GPUI's view.
    parent: Retained<NSView>,
    keyboard: Keyboard,
    /// The web view does not keep it alive by itself.
    _delegate: Retained<Delegate>,
}

impl PlayerHost for SystemPlayerHost {
    type Window = dyn HasWindowHandle;
    type Player = SystemPlayer;

    fn support(&self) -> Result<(), PlayerError> {
        // WebKit is part of every macOS we run on.
        Ok(())
    }

    fn open(
        &self,
        window: &Self::Window,
        setup: &PlayerSetup,
        events: PlayerEvents,
    ) -> Result<SystemPlayer, PlayerError> {
        let failed = |why: &str| PlayerError::Failed(why.to_owned());
        let main_thread = MainThreadMarker::new().ok_or_else(|| failed("not the main thread"))?;
        let parent = view_of(window, main_thread).ok_or_else(|| failed("no view"))?;
        let address = NSURL::URLWithString(&NSString::from_str(PAGE_ADDRESS));
        let address = address.ok_or_else(|| failed("no address for the page"))?;
        let delegate = Delegate::new(main_thread, PageLink::new(setup, events));
        let web = web_view(main_thread, &delegate);
        web.setHidden(true);
        parent.addSubview(&web);
        // SAFETY: our own page and address, on the main thread; the delegate
        // that judges this first load is set.
        let _ = unsafe { web.loadHTMLString_baseURL(&NSString::from_str(PAGE), Some(&address)) };
        Ok(SystemPlayer {
            keyboard: Keyboard::watch(&web, &parent),
            web,
            parent,
            _delegate: delegate,
        })
    }
}

/// The view GPUI draws into.
fn view_of(window: &dyn HasWindowHandle, _: MainThreadMarker) -> Option<Retained<NSView>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: GPUI gives the `NSView` it draws into, alive as long as its
    // window, and we are on the main thread; retained, it outlives it.
    unsafe { Retained::retain(handle.ns_view.as_ptr().cast::<NSView>()) }
}

/// A web view that keeps nothing and hears our page alone, not laid yet.
fn web_view(main_thread: MainThreadMarker, delegate: &Retained<Delegate>) -> Retained<WKWebView> {
    // SAFETY: plain settings of an object just created, on the main thread.
    let configuration = unsafe {
        let configuration = WKWebViewConfiguration::new(main_thread);
        // F537: cookies and cache in memory, gone with the web view.
        let store = WKWebsiteDataStore::nonPersistentDataStore(main_thread);
        configuration.setWebsiteDataStore(&store);
        // "Watch" was the click: the sound needs no other one in the page.
        configuration.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::empty());
        configuration.setAllowsAirPlayForMediaPlayback(false);
        // No window without a click; `delegate` never gives one anyway.
        let preferences = configuration.preferences();
        preferences.setJavaScriptCanOpenWindowsAutomatically(false);
        configuration
    };
    let size = NSRect::new(NSPoint::ZERO, NSSize::new(320.0, 200.0));
    // SAFETY: the delegate implements the three protocols, and lives until
    // `SystemPlayer::drop` has taken it off; the rest are plain settings.
    let web = unsafe {
        configuration
            .userContentController()
            .addScriptMessageHandler_name(
                ProtocolObject::from_ref(&**delegate),
                &NSString::from_str(CHANNEL),
            );
        let web = WKWebView::initWithFrame_configuration(
            WKWebView::alloc(main_thread),
            size,
            &configuration,
        );
        web.setNavigationDelegate(Some(ProtocolObject::from_ref(&**delegate)));
        web.setUIDelegate(Some(ProtocolObject::from_ref(&**delegate)));
        // A link pressed hard would load its page over the player.
        web.setAllowsLinkPreview(false);
        web
    };
    // F537: a file dropped on the player is not given to the page.
    web.unregisterDraggedTypes();
    web
}

/// Rectangle of the player in a view of this height, whose vertical axis goes
/// down if `flipped`; `None` for a place that is none.
fn rectangle(frame: PlayerFrame, height: f64, flipped: bool) -> Option<NSRect> {
    let given = [frame.x, frame.y, frame.width, frame.height];
    if !given.iter().all(|one| one.is_finite()) {
        return None;
    }
    let [x, top, width, tall] = given.map(f64::from);
    let (width, tall) = (width.max(0.0), tall.max(0.0));
    let y = if flipped { top } else { height - top - tall };
    Some(NSRect::new(NSPoint::new(x, y), NSSize::new(width, tall)))
}

/// Runs this script in the page, without waiting.
fn run(web: &WKWebView, script: &str) {
    let ignored: Option<&DynBlock<dyn Fn(*mut AnyObject, *mut NSError)>> = None;
    // SAFETY: on the main thread, where the web view lives; no answer is
    // asked, a page without the function does nothing.
    unsafe { web.evaluateJavaScript_completionHandler(&NSString::from_str(script), ignored) };
}

impl PlayerControls for SystemPlayer {
    fn order(&mut self, order: PlayerOrder) {
        run(&self.web, &script::order(order));
    }
}

impl PlayerSurface for SystemPlayer {
    fn place(&mut self, frame: PlayerFrame) {
        let flipped = self.parent.isFlipped();
        let Some(rectangle) = rectangle(frame, self.parent.bounds().size.height, flipped) else {
            return;
        };
        // Kept at the same distance from the top when the window grows: the
        // place, unchanged, is then not given again.
        self.web.setAutoresizingMask(if flipped {
            NSAutoresizingMaskOptions::ViewNotSizable
        } else {
            NSAutoresizingMaskOptions::ViewMinYMargin
        });
        self.web.setFrame(rectangle);
    }

    fn show(&mut self, shown: PlayerShown) {
        let hidden = shown == PlayerShown::Hidden;
        if hidden {
            self.keyboard.give_back();
        }
        self.web.setHidden(hidden);
    }
}

impl Drop for SystemPlayer {
    /// The web view and its page process go with its last reference: ours, once
    /// the window and the configuration have let go of theirs.
    fn drop(&mut self) {
        self.keyboard.give_back();
        // SAFETY: on the main thread, where the web view lives. The channel
        // is taken off because the configuration keeps the delegate alive.
        unsafe {
            self.web.stopLoading();
            let controller = self.web.configuration().userContentController();
            controller.removeAllScriptMessageHandlers();
            self.web.setNavigationDelegate(None);
            self.web.setUIDelegate(None);
        }
        self.web.removeFromSuperview();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: PlayerFrame = PlayerFrame {
        x: 10.0,
        y: 20.0,
        width: 640.0,
        height: 360.0,
    };

    #[test]
    fn the_place_counts_from_the_top_whatever_the_axis() {
        let size = NSSize::new(640.0, 360.0);
        let down = rectangle(FRAME, 600.0, true).unwrap();
        assert_eq!(down, NSRect::new(NSPoint::new(10.0, 20.0), size));
        let up = rectangle(FRAME, 600.0, false).unwrap();
        assert_eq!(up, NSRect::new(NSPoint::new(10.0, 220.0), size));
    }

    /// AppKit stops the application on a rectangle that is not a number.
    #[test]
    fn a_place_that_is_none_is_ignored() {
        for odd in [f32::NAN, f32::INFINITY] {
            assert_eq!(
                rectangle(PlayerFrame { x: odd, ..FRAME }, 600.0, true),
                None
            );
        }
        let negative = PlayerFrame {
            width: -1.0,
            ..FRAME
        };
        let laid = rectangle(negative, 600.0, true).unwrap();
        assert_eq!(laid.size.width, 0.0);
    }

    /// F538: always there, and asking loads nothing.
    #[test]
    fn the_component_is_part_of_the_system() {
        assert_eq!(SystemPlayerHost.support(), Ok(()));
    }
}
