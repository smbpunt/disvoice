//! No reading of the setting: animations as usual.

use disvoice_client_core::desktop::{MotionPreference, MotionSetting};

/// Reading that never asks for fewer animations.
pub(super) struct Unavailable;

impl MotionSetting for Unavailable {
    fn read(&self) -> MotionPreference {
        MotionPreference::Full
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F497: without a setting, animations as usual.
    #[test]
    fn animations_as_usual() {
        assert_eq!(Unavailable.read(), MotionPreference::Full);
    }
}
