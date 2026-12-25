//! "Reduce motion" of macOS, as `NSWorkspace` tells it. Callable from any
//! thread: neither the class nor the property is bound to the main one.

use disvoice_client_core::desktop::{MotionPreference, MotionSetting};
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;

/// Reading of "Reduce motion".
pub(super) struct ReduceMotion;

impl MotionSetting for ReduceMotion {
    fn read(&self) -> MotionPreference {
        // The engine reads from a thread that has no pool of its own.
        let reduced = autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
        });
        if reduced {
            MotionPreference::Reduced
        } else {
            MotionPreference::Full
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    /// F497: the reading says what the settings of this Mac hold, whatever it
    /// is, from a thread that is not the main one. The settings hold no value
    /// until the switch is first used.
    #[test]
    fn the_setting_of_this_mac_is_read() {
        let output = Command::new("/usr/bin/defaults")
            .args(["read", "com.apple.universalaccess", "reduceMotion"])
            .output()
            .expect("defaults runs");
        let held = if String::from_utf8_lossy(&output.stdout).trim() == "1" {
            MotionPreference::Reduced
        } else {
            MotionPreference::Full
        };
        assert_eq!(ReduceMotion.read(), held);
    }
}
