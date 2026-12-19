//! No icon: on a system without an implementation, or refused by the
//! system.

use disvoice_client_core::desktop::{TrayIcon, TrayLook, TrayMenu};

pub(super) struct Unavailable;

impl TrayIcon for Unavailable {
    fn available(&self) -> bool {
        false
    }

    fn show(&mut self, _look: TrayLook) {}

    fn set_menu(&mut self, _menu: &TrayMenu) {}
}
