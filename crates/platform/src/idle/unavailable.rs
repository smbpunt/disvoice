//! Idle reading on a system with no implementation (F292): always
//! unavailable, so the client never goes "Away" by itself there.

use disvoice_client_core::presence::{IdleReading, IdleSource};

/// Source that never reads anything.
pub(crate) struct Unavailable;

impl IdleSource for Unavailable {
    fn supported(&self) -> bool {
        false
    }

    fn read(&self) -> IdleReading {
        IdleReading::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F292: not supported, and "unavailable", without panicking.
    #[test]
    fn every_reading_is_unavailable() {
        assert!(!Unavailable.supported());
        assert_eq!(Unavailable.read(), IdleReading::Unavailable);
    }
}
