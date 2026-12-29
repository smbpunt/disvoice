//! The icon in the menu bar (T116): `NSStatusItem`, its image drawn by
//! `picture`, a target of our own for the clicks. A menu set on the item would take
//! the left click, which must bring the window back: the menu is popped
//! up under the icon on a right click instead
//! (`popUpMenuPositioningItem:atLocation:inView:`; `popUpStatusItemMenu:`
//! is deprecated).
//!
//! AppKit is used on the main thread only. The engine calls from its own
//! thread: each order is sent to the main queue, with a shared handle on
//! the icon that is only touched there, and the last handle is dropped
//! there too.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use dispatch2::{DispatchQueue, MainThreadBound};
use disvoice_client_core::desktop::{
    TrayAction, TrayEvent, TrayEvents, TrayIcon, TrayMenu, TrayVoice,
};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
    NSApplication, NSBitmapFormat, NSBitmapImageRep, NSCellImagePosition, NSControlStateValueOff,
    NSControlStateValueOn, NSDeviceRGBColorSpace, NSEventMask, NSEventModifierFlags, NSEventType,
    NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSView,
};
use objc2_foundation::{NSPoint, NSSize, NSString};

use super::canvas::Picture;
use super::picture;

/// Side of the image in the menu bar, in points.
const SIDE: usize = 16;
/// Densities the image is drawn for: the system takes the one of the screen
/// the bar is on.
const DENSITIES: [usize; 2] = [1, 2];

/// The image of a voice state (F351): its circle in voice, the logo out of
/// voice, which takes the colour of the menu bar (a template image).
/// `None` if the system refuses.
fn image(voice: TrayVoice) -> Option<Retained<NSImage>> {
    let points = NSSize::new(SIDE as f64, SIDE as f64);
    let image = NSImage::initWithSize(NSImage::alloc(), points);
    for density in DENSITIES {
        let side = SIDE * density;
        let picture =
            picture::circle(voice, side).unwrap_or_else(|| picture::logo(side, [0, 0, 0]));
        let pixels = bitmap(&picture)?;
        pixels.setSize(points);
        image.addRepresentation(&pixels);
    }
    image.setTemplate(voice == TrayVoice::OutOfVoice);
    image.setAccessibilityDescription(Some(&NSString::from_str("Disvoice")));
    Some(image)
}

/// The pixels of `picture` as AppKit draws them.
fn bitmap(picture: &Picture) -> Option<Retained<NSBitmapImageRep>> {
    let side = picture.side() as isize;
    // SAFETY: a null `planes` makes AppKit allocate the pixels itself; the
    // name of the colour space is a constant of AppKit.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bitmapFormat_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            side,
            side,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            NSBitmapFormat::AlphaNonpremultiplied,
            side * 4,
            32,
        )
    }?;
    let bytes = picture.rgba();
    let data = bitmap.bitmapData();
    if data.is_null() {
        return None;
    }
    // SAFETY: `data` is the memory AppKit allocated above, `side` rows of
    // `side` × 4 bytes as asked, that is `bytes.len()`; nothing else reads
    // or writes it before this function returns, and `bytes` is ours.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len()) };
    Some(bitmap)
}

/// What the target of the clicks keeps: where the clicks go, the menu to
/// pop up and the action of each of its entries, by tag.
struct Ivars {
    clicks: TrayEvents,
    menu: RefCell<Option<Retained<NSMenu>>>,
    actions: RefCell<Vec<TrayAction>>,
}

define_class!(
    // SAFETY: `NSObject` has no subclassing requirement; the class does not
    // implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DisvoiceTrayTarget"]
    #[ivars = Ivars]
    struct Target;

    // SAFETY: `NSObjectProtocol` has no safety requirement.
    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        /// The icon's button: a left click brings the window back, a right
        /// click (or a control-click) opens the menu under the icon.
        // SAFETY: an action method, `void` return, one object argument.
        #[unsafe(method(clicked:))]
        fn clicked(&self, sender: Option<&NSView>) {
            let mtm = self.mtm();
            let secondary = NSApplication::sharedApplication(mtm)
                .currentEvent()
                .is_some_and(|event| {
                    event.r#type() == NSEventType::RightMouseUp
                        || event.modifierFlags().contains(NSEventModifierFlags::Control)
                });
            if !secondary {
                (self.ivars().clicks)(TrayEvent::Action(TrayAction::Open));
                return;
            }
            let menu = self.ivars().menu.borrow().clone();
            if let (Some(menu), Some(button)) = (menu, sender) {
                let below = NSPoint::new(0.0, button.bounds().size.height + 4.0);
                menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(button));
            }
        }

        /// A menu entry, found by its tag.
        // SAFETY: an action method, `void` return, one object argument.
        #[unsafe(method(chosen:))]
        fn chosen(&self, sender: &NSMenuItem) {
            let action = usize::try_from(sender.tag())
                .ok()
                .and_then(|index| self.ivars().actions.borrow().get(index).copied());
            if let Some(action) = action {
                (self.ivars().clicks)(TrayEvent::Action(action));
            }
        }
    }
);

impl Target {
    fn new(clicks: TrayEvents, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            clicks,
            menu: RefCell::new(None),
            actions: RefCell::new(Vec::new()),
        });
        // SAFETY: `init` of `NSObject`, on an allocated instance whose
        // ivars are set.
        unsafe { msg_send![super(this), init] }
    }
}

/// The status item and the target of its clicks, on the main thread.
struct Shown {
    item: Retained<NSStatusItem>,
    target: Retained<Target>,
    /// The voice state whose image is in the bar.
    voice: Cell<Option<TrayVoice>>,
}

impl Shown {
    /// Shows the image of `voice`; already in the bar, AppKit is not
    /// called.
    fn show(&self, voice: TrayVoice, mtm: MainThreadMarker) {
        if self.voice.get() == Some(voice) {
            return;
        }
        let Some(button) = self.item.button(mtm) else {
            return;
        };
        let image = image(voice);
        button.setImage(image.as_deref());
        button.setImagePosition(NSCellImagePosition::ImageLeft);
        // Without an image (never seen), the name stands in for it.
        let text = if image.is_some() { "" } else { "Disvoice" };
        button.setTitle(&NSString::from_str(text));
        self.voice.set(Some(voice));
    }

    fn set_menu(&self, menu: &TrayMenu, mtm: MainThreadMarker) {
        let built = NSMenu::new(mtm);
        built.setAutoenablesItems(false);
        let mut actions = Vec::new();
        for (index, group) in menu.groups.iter().enumerate() {
            if index > 0 {
                built.addItem(&NSMenuItem::separatorItem(mtm));
            }
            for entry in group {
                // SAFETY: `chosen:` is a method of `Target`, set as the
                // item's target below; the strings are valid.
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &NSString::from_str(&entry.label),
                        Some(sel!(chosen:)),
                        &NSString::new(),
                    )
                };
                // SAFETY: the target implements `chosen:`; the menu item
                // keeps it weakly, `Shown` keeps it alive.
                unsafe { item.setTarget(Some(&self.target)) };
                item.setTag(actions.len() as isize);
                item.setEnabled(entry.enabled);
                item.setState(if entry.checked {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                built.addItem(&item);
                actions.push(entry.action);
            }
        }
        *self.target.ivars().actions.borrow_mut() = actions;
        *self.target.ivars().menu.borrow_mut() = Some(built);
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

/// The engine's handle on the icon.
pub(super) struct MacTray {
    shown: Option<Arc<MainThreadBound<Shown>>>,
}

impl MacTray {
    /// The status item, on the main thread; `None` elsewhere.
    pub(super) fn open(clicks: TrayEvents) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let target = Target::new(clicks, mtm);
        let button = item.button(mtm)?;
        // SAFETY: `clicked:` is a method of `Target`; the button keeps its
        // target weakly, `Shown` keeps it alive.
        unsafe {
            button.setTarget(Some(&target));
            button.setAction(Some(sel!(clicked:)));
        }
        button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        let shown = Shown {
            item,
            target,
            voice: Cell::new(None),
        };
        shown.show(TrayVoice::OutOfVoice, mtm);
        Some(Self {
            shown: Some(Arc::new(MainThreadBound::new(shown, mtm))),
        })
    }

    /// Runs `order` on the main queue, with the icon.
    fn on_main(&self, order: impl FnOnce(&Shown, MainThreadMarker) + Send + 'static) {
        let Some(shown) = self.shown.clone() else {
            return;
        };
        DispatchQueue::main().exec_async(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                order(shown.get(mtm), mtm);
            }
        });
    }
}

impl TrayIcon for MacTray {
    fn available(&self) -> bool {
        true
    }

    fn show(&mut self, voice: TrayVoice) {
        self.on_main(move |shown, mtm| shown.show(voice, mtm));
    }

    fn set_menu(&mut self, menu: &TrayMenu) {
        let menu = menu.clone();
        self.on_main(move |shown, mtm| shown.set_menu(&menu, mtm));
    }
}

impl Drop for MacTray {
    /// The icon leaves the bar on the main queue, never by waiting for it
    /// from another thread.
    fn drop(&mut self) {
        if let Some(shown) = self.shown.take() {
            DispatchQueue::main().exec_async(move || drop(shown));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F351, X147: every image is drawn for both densities at the same size
    /// in points; only the logo, out of voice, takes the bar's colour.
    #[test]
    fn each_voice_state_has_its_image() {
        for voice in [
            TrayVoice::OutOfVoice,
            TrayVoice::InVoice,
            TrayVoice::Speaking,
            TrayVoice::MicMuted,
            TrayVoice::SoundMuted,
        ] {
            let image = image(voice).expect("image");
            assert_eq!(image.isTemplate(), voice == TrayVoice::OutOfVoice);
            assert_eq!(image.size(), NSSize::new(16.0, 16.0));
            let drawn: Vec<_> = image
                .representations()
                .to_vec()
                .iter()
                .map(|pixels| (pixels.pixelsWide(), pixels.size().width))
                .collect();
            assert_eq!(drawn, [(16, 16.0), (32, 16.0)], "{voice:?}");
        }
    }

    /// The pixels reach AppKit as drawn.
    #[test]
    fn the_bitmap_holds_the_picture() {
        let picture = picture::circle(TrayVoice::MicMuted, 16).expect("circle");
        let bitmap = bitmap(&picture).expect("bitmap");
        assert_eq!(bitmap.bytesPerRow(), 16 * 4);
        let bytes = picture.rgba();
        // SAFETY: the bitmap, alive here, holds 16 rows of 16 × 4 bytes.
        let held = unsafe { std::slice::from_raw_parts(bitmap.bitmapData(), bytes.len()) };
        assert_eq!(held, bytes);
    }
}
