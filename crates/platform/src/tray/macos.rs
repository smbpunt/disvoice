//! The icon in the menu bar (T116): `NSStatusItem`, its image a template
//! system symbol drawn in the bar's colour, a dot as the button's title,
//! a target of our own for the clicks. A menu set on the item would take
//! the left click, which must bring the window back: the menu is popped
//! up under the icon on a right click instead
//! (`popUpMenuPositioningItem:atLocation:inView:`; `popUpStatusItemMenu:`
//! is deprecated).
//!
//! AppKit is used on the main thread only. The engine calls from its own
//! thread: each order is sent to the main queue, with a shared handle on
//! the icon that is only touched there, and the last handle is dropped
//! there too.

use std::cell::RefCell;
use std::sync::Arc;

use dispatch2::{DispatchQueue, MainThreadBound};
use disvoice_client_core::desktop::{
    TrayAction, TrayEvent, TrayEvents, TrayIcon, TrayLook, TrayMenu, TrayVoice,
};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSCellImagePosition, NSColor, NSControlStateValueOff, NSControlStateValueOn,
    NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSImageSymbolConfiguration, NSMenu,
    NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength, NSView,
};
use objc2_foundation::{NSPoint, NSString};

/// Image of a voice state: a system symbol (macOS 11 and later), drawn
/// as a template in the bar's colour, or lit in green while I speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Symbol {
    name: &'static str,
    lit: bool,
}

/// The image of each voice state (F351): "speaking" is the "in voice"
/// disc lit in green, which stands out at the bar's size.
fn symbol(voice: TrayVoice) -> Symbol {
    let (name, lit) = match voice {
        TrayVoice::OutOfVoice => ("waveform", false),
        TrayVoice::InVoice => ("waveform.circle.fill", false),
        TrayVoice::Speaking => ("waveform.circle.fill", true),
        TrayVoice::MicMuted => ("mic.slash.fill", false),
        TrayVoice::SoundMuted => ("speaker.slash.fill", false),
    };
    Symbol { name, lit }
}

/// The image of `symbol`, `None` if the system lacks it.
fn image(symbol: Symbol) -> Option<Retained<NSImage>> {
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(symbol.name),
        Some(&NSString::from_str("Disvoice")),
    )?;
    if !symbol.lit {
        image.setTemplate(true);
        return Some(image);
    }
    let green = NSImageSymbolConfiguration::configurationWithHierarchicalColor(
        &NSColor::systemGreenColor(),
    );
    let lit = image.imageWithSymbolConfiguration(&green).unwrap_or(image);
    lit.setTemplate(false);
    Some(lit)
}

/// Title next to the image: the dot of the unreads (F354), or nothing.
fn title(dot: bool) -> &'static str {
    if dot { "•" } else { "" }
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
}

impl Shown {
    fn show(&self, look: TrayLook, mtm: MainThreadMarker) {
        let Some(button) = self.item.button(mtm) else {
            return;
        };
        let image = image(symbol(look.voice));
        button.setImage(image.as_deref());
        button.setImagePosition(NSCellImagePosition::ImageLeft);
        // Without a symbol (never seen), the name stands in for the image.
        let text = match image {
            Some(_) => title(look.dot),
            None => "Disvoice",
        };
        button.setTitle(&NSString::from_str(text));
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
        let shown = Shown { item, target };
        shown.show(
            TrayLook {
                voice: TrayVoice::OutOfVoice,
                dot: false,
            },
            mtm,
        );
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

    fn show(&mut self, look: TrayLook) {
        self.on_main(move |shown, mtm| shown.show(look, mtm));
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

    /// F351: one image per voice state, the dot as the title; only
    /// "speaking" is lit.
    #[test]
    fn each_voice_state_has_its_symbol() {
        let symbols = [
            TrayVoice::OutOfVoice,
            TrayVoice::InVoice,
            TrayVoice::Speaking,
            TrayVoice::MicMuted,
            TrayVoice::SoundMuted,
        ]
        .map(symbol);
        for (index, image) in symbols.iter().enumerate() {
            assert!(!symbols[index + 1..].contains(image), "{image:?}");
        }
        let lit: Vec<bool> = symbols.iter().map(|symbol| symbol.lit).collect();
        assert_eq!(lit, [false, false, true, false, false]);
        assert_eq!(title(true), "•");
        assert_eq!(title(false), "");
    }
}
