//! No reading of the "Do not disturb" mode: the box is greyed (F349) and
//! message sounds play as usual.

use disvoice_client_core::desktop::{QuietHours, QuietMode};

/// Reading that never tells anything.
pub(super) struct Unavailable;

impl QuietHours for Unavailable {
    fn available(&self) -> bool {
        false
    }

    fn read(&self) -> QuietMode {
        QuietMode::Inactive
    }
}
