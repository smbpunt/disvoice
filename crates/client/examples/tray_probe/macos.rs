//! macOS side: `NSStatusItem`, the GPUI window's `NSWindow`, the Dock
//! tile badge and `SMAppService`. Main thread only: every entry point
//! checks for it.

use std::time::{Duration, Instant};

use gpui::Window;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{
    NSApplication, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength, NSView, NSWindow,
};
use objc2_foundation::{NSBundle, NSRect, NSString};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Icon of each voice state: out of voice, in voice, microphone muted,
/// sound muted. System symbols stand in for the client's own template
/// images.
const SYMBOLS: [&str; 4] = ["circle", "waveform", "mic.slash", "speaker.slash"];

/// Menu of the icon (spec § 4), built but not attached: attached, it would
/// take the click that reopens the window.
const MENU: [&str; 8] = [
    "Open Disvoice",
    "Mute microphone",
    "Mute sound",
    "Online",
    "Away",
    "Do not disturb",
    "Invisible",
    "Quit",
];

/// The status item and its four images.
pub struct Tray {
    item: Retained<NSStatusItem>,
    images: Vec<Retained<NSImage>>,
    mtm: MainThreadMarker,
}

impl Tray {
    pub fn create() -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let mut images = Vec::with_capacity(SYMBOLS.len());
        for symbol in SYMBOLS {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(symbol),
                Some(&NSString::from_str("Disvoice")),
            )?;
            // Template: drawn in the menu bar's colour, light or dark.
            image.setTemplate(true);
            images.push(image);
        }
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let tray = Self { item, images, mtm };
        tray.set_state(0).then_some(tray)
    }

    pub fn build_menu(&mut self) -> bool {
        let menu = NSMenu::new(self.mtm);
        for (index, title) in MENU.iter().enumerate() {
            if index == 3 || index == 7 {
                menu.addItem(&NSMenuItem::separatorItem(self.mtm));
            }
            // SAFETY: no action, so no selector to check against a target;
            // the strings are valid `NSString`s.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    self.mtm.alloc(),
                    &NSString::from_str(title),
                    None,
                    &NSString::new(),
                )
            };
            menu.addItem(&item);
        }
        menu.numberOfItems() == MENU.len() as isize + 2
    }

    pub fn set_state(&self, state: usize) -> bool {
        let Some(button) = self.item.button(self.mtm) else {
            return false;
        };
        button.setImage(Some(&self.images[state % self.images.len()]));
        true
    }

    pub fn is_visible(&self) -> bool {
        self.item.isVisible()
    }

    pub fn remove(self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

/// The `NSWindow` behind a GPUI window.
#[derive(Clone)]
pub struct NativeWindow {
    window: Retained<NSWindow>,
}

/// Window frame and frame of its screen, in points.
#[derive(Debug, PartialEq)]
pub struct Placement {
    frame: (f64, f64, f64, f64),
    screen: Option<(f64, f64, f64, f64)>,
}

impl NativeWindow {
    pub fn of(window: &Window) -> Option<Self> {
        MainThreadMarker::new()?;
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return None;
        };
        // SAFETY: GPUI gives the `NSView` it draws into, alive as long as
        // its window, and we are on the main thread (checked above).
        let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        Some(Self {
            window: view.window()?,
        })
    }

    /// What the close button does: asks the delegate (GPUI's) whether the
    /// window may close, which runs `on_window_should_close`. No input
    /// event is made.
    pub fn request_close(&self) {
        let Some(delegate) = self.window.delegate() else {
            return;
        };
        // SAFETY: GPUI's window delegate implements `windowShouldClose:`
        // (`BOOL` return, `NSWindow` argument); main thread.
        let _: Bool = unsafe { msg_send![&*delegate, windowShouldClose: &*self.window] };
    }

    pub fn hide(&self) {
        self.window.orderOut(None);
    }

    pub fn reopen(&self) {
        self.window.makeKeyAndOrderFront(None);
    }

    pub fn is_shown(&self) -> bool {
        self.window.isVisible()
    }

    pub fn placement(&self) -> Placement {
        Placement {
            frame: rect(self.window.frame()),
            screen: self.window.screen().map(|screen| rect(screen.frame())),
        }
    }
}

fn rect(rect: NSRect) -> (f64, f64, f64, f64) {
    (
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    )
}

/// Processor time used by the whole process, user and system.
pub fn cpu_time() -> Duration {
    // SAFETY: `rusage` is plain data, zero is a valid value.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `usage` is a valid, writable `rusage`.
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0 {
        return Duration::ZERO;
    }
    let time = |value: libc::timeval| {
        Duration::from_secs(value.tv_sec as u64) + Duration::from_micros(value.tv_usec as u64)
    };
    time(usage.ru_utime) + time(usage.ru_stime)
}

/// The Dock tile badge.
pub struct Badge {
    mtm: MainThreadMarker,
}

impl Badge {
    pub fn new(_: &NativeWindow) -> Option<Self> {
        Some(Self {
            mtm: MainThreadMarker::new()?,
        })
    }

    pub fn set(&self, label: Option<&str>) -> bool {
        let label = label.map(NSString::from_str);
        NSApplication::sharedApplication(self.mtm)
            .dockTile()
            .setBadgeLabel(label.as_deref());
        true
    }

    /// The label read back from the Dock tile.
    pub fn read(&self) -> Option<Option<String>> {
        let label = NSApplication::sharedApplication(self.mtm)
            .dockTile()
            .badgeLabel();
        Some(label.map(|label| label.to_string()))
    }
}

/// (e) `SMAppService.mainApp`: state, register, state, unregister, state.
/// Outside a bundle, only the state is read.
pub fn login_item() {
    let bundle = NSBundle::mainBundle().bundleIdentifier();
    println!("(e) bundle: {:?}", bundle.as_ref().map(|id| id.to_string()));
    // SAFETY: class method without argument, available from macOS 13.
    let service = unsafe { SMAppService::mainAppService() };
    println!("(e) state before: {}", status(&service));
    if bundle.is_none() {
        println!("(e) outside a bundle: registration not tried");
        return;
    }
    let start = Instant::now();
    // SAFETY: `service` is a valid `SMAppService`.
    let registered = unsafe { service.registerAndReturnError() };
    println!(
        "(e) register: {} in {:.3} ms, state {}",
        outcome(&registered),
        start.elapsed().as_secs_f64() * 1000.0,
        status(&service),
    );
    let start = Instant::now();
    // SAFETY: as above; unregistering what is not registered only fails.
    let unregistered = unsafe { service.unregisterAndReturnError() };
    println!(
        "(e) unregister: {} in {:.3} ms, state {}",
        outcome(&unregistered),
        start.elapsed().as_secs_f64() * 1000.0,
        status(&service),
    );
}

fn status(service: &SMAppService) -> &'static str {
    // SAFETY: `service` is a valid `SMAppService`.
    match unsafe { service.status() } {
        SMAppServiceStatus::NotRegistered => "NotRegistered",
        SMAppServiceStatus::Enabled => "Enabled",
        SMAppServiceStatus::RequiresApproval => "RequiresApproval",
        SMAppServiceStatus::NotFound => "NotFound",
        _ => "unknown",
    }
}

fn outcome(result: &Result<(), Retained<objc2_foundation::NSError>>) -> String {
    match result {
        Ok(()) => "ok".to_owned(),
        Err(error) => format!("error {} ({})", error.code(), error.localizedDescription()),
    }
}
