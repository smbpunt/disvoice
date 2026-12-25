//! Power assertion of macOS: the display does not sleep for lack of input,
//! nor, as a consequence, the computer. IOKit has no binding among our
//! dependencies: its two functions are declared here.

use objc2_core_foundation::CFString;

use super::{REASON, Token};

/// `kIOPMAssertPreventUserIdleDisplaySleep`.
const NO_DISPLAY_SLEEP: &str = "PreventUserIdleDisplaySleep";
/// `kIOPMAssertionLevelOn`.
const LEVEL_ON: u32 = 255;
/// `kIOReturnSuccess`.
const SUCCESS: i32 = 0;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    /// `IOReturn IOPMAssertionCreateWithName(CFStringRef AssertionType,
    /// IOPMAssertionLevel AssertionLevel, CFStringRef AssertionName,
    /// IOPMAssertionID *AssertionID)`.
    fn IOPMAssertionCreateWithName(
        kind: &CFString,
        level: u32,
        name: &CFString,
        id: *mut u32,
    ) -> i32;

    /// `IOReturn IOPMAssertionRelease(IOPMAssertionID AssertionID)`.
    fn IOPMAssertionRelease(id: u32) -> i32;
}

/// The assertion is refused.
#[derive(Debug, thiserror::Error)]
#[error("power assertion refused ({0:#x})")]
pub(super) struct Refused(i32);

/// An assertion held, released when dropped.
pub(super) struct Assertion(u32);

impl Token for Assertion {
    type Error = Refused;

    fn ask() -> Result<Self, Refused> {
        let kind = CFString::from_static_str(NO_DISPLAY_SLEEP);
        let name = CFString::from_static_str(REASON);
        let mut id = 0;
        // SAFETY: both strings and `id` are valid for the whole call, which
        // keeps none of the pointers; callable from any thread.
        let result = unsafe { IOPMAssertionCreateWithName(&kind, LEVEL_ON, &name, &mut id) };
        if result == SUCCESS {
            Ok(Self(id))
        } else {
            Err(Refused(result))
        }
    }
}

impl Drop for Assertion {
    fn drop(&mut self) {
        // SAFETY: `self.0` was given by `IOPMAssertionCreateWithName` and is
        // released once, here; callable from any thread.
        let result = unsafe { IOPMAssertionRelease(self.0) };
        if result != SUCCESS {
            tracing::warn!("power assertion not released ({result:#x})");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use disvoice_client_core::desktop::ScreenAwake;

    use super::super::Request;
    use super::*;

    /// Number of requests of this process that the system lists.
    fn listed() -> usize {
        let output = Command::new("/usr/bin/pmset")
            .args(["-g", "assertions"])
            .output()
            .expect("pmset runs");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let pid = format!("pid {}(", std::process::id());
        let ours = |line: &&str| {
            line.contains(&pid) && line.contains(NO_DISPLAY_SLEEP) && line.contains(REASON)
        };
        text.lines().filter(ours).count()
    }

    /// F489: the system lists one request, even asked for twice, and none
    /// once it is given back. No other test of this process asks for one.
    #[test]
    fn the_system_lists_the_request_until_it_is_given_back() {
        let screen = Request::<Assertion>::default();
        assert_eq!(listed(), 0);
        screen.hold();
        assert_eq!(listed(), 1);
        screen.hold();
        assert_eq!(listed(), 1, "asked once");
        screen.release();
        assert_eq!(listed(), 0);
    }
}
