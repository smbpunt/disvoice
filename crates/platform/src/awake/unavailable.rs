//! Nothing keeps the screen on: it sleeps as the system is set to.

use disvoice_client_core::desktop::ScreenAwake;

/// Screen that cannot be kept on.
pub(super) struct Unavailable;

impl ScreenAwake for Unavailable {
    fn hold(&self) {}

    fn release(&self) {}
}

#[cfg(test)]
mod tests {
    /// F489: on a system without it, asking does nothing and does not fail.
    #[test]
    fn asking_does_nothing() {
        let screen = super::super::system();
        screen.hold();
        screen.release();
    }
}
