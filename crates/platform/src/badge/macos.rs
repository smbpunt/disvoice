//! The Dock icon's label (T116: written and read back as is, a fraction
//! of a millisecond). AppKit on the main thread: each change goes through
//! the main queue.

use dispatch2::DispatchQueue;
use disvoice_client_core::desktop::{AppBadge, Badge};
use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;
use objc2_foundation::NSString;

pub(super) struct DockBadge;

impl AppBadge for DockBadge {
    fn show(&mut self, badge: Badge) {
        let label = badge.label();
        DispatchQueue::main().exec_async(move || {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let label = label.as_deref().map(NSString::from_str);
            NSApplication::sharedApplication(mtm)
                .dockTile()
                .setBadgeLabel(label.as_deref());
        });
    }
}
