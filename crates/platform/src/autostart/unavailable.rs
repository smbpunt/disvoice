//! No launch at session start.

use disvoice_client_core::desktop::{Autostart, AutostartError};

pub(super) struct Unavailable;

impl Autostart for Unavailable {
    fn available(&self) -> bool {
        false
    }

    fn enabled(&self) -> Result<bool, AutostartError> {
        Err(AutostartError::Unavailable)
    }

    fn set(&self, _on: bool) -> Result<(), AutostartError> {
        Err(AutostartError::Unavailable)
    }
}
