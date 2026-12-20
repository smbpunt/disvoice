//! No notification: on a system without an implementation, or outside an
//! application bundle on macOS. The authorization says so (F348, F129
//! extended).

use disvoice_client_core::desktop::{
    Authorization, Notifier, NotifierEvent, NotifierEvents, SystemNotification,
};

pub(super) struct Unavailable {
    pub(super) events: NotifierEvents,
}

impl Notifier for Unavailable {
    fn authorize(&mut self, _ask: bool) {
        (self.events)(NotifierEvent::Authorization(Authorization::Unavailable));
    }

    fn show(&mut self, _notification: &SystemNotification) {}

    fn open_settings(&mut self) {}
}
