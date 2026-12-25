//! macOS idle reading (T99): seconds since the last input event of the
//! session, lock read in the session dictionary, sleeping main display.
//!
//! Nothing here asks for a permission. The values of the session dictionary
//! (user name, UID) are never logged.

use disvoice_client_core::presence::{IdleReading, IdleSource};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, CFType};
use objc2_core_graphics::{
    CGDisplayIsAsleep, CGEventSource, CGEventSourceStateID, CGEventType, CGMainDisplayID,
    CGSessionCopyCurrentDictionary,
};

use super::{idle_from_seconds, reading};

/// `kCGAnyInputEventType` (`~0`), not exported by `objc2-core-graphics`.
const ANY_INPUT_EVENT: CGEventType = CGEventType(u32::MAX);
/// Present and true while the screen is locked; absent otherwise.
const SCREEN_IS_LOCKED_KEY: &str = "CGSSessionScreenIsLocked";

/// Idle source of macOS.
pub(crate) struct MacIdle;

impl IdleSource for MacIdle {
    fn supported(&self) -> bool {
        true
    }

    fn read(&self) -> IdleReading {
        let seconds = CGEventSource::seconds_since_last_event_type(
            CGEventSourceStateID::CombinedSessionState,
            ANY_INPUT_EVENT,
        );
        let display_asleep = CGDisplayIsAsleep(CGMainDisplayID());
        reading(idle_from_seconds(seconds), screen_locked(), display_asleep)
    }
}

/// Locked screen, or sleeping main display.
pub(super) fn screen_off() -> bool {
    screen_locked() == Some(true) || CGDisplayIsAsleep(CGMainDisplayID())
}

/// Whether the screen is locked; `None` without a session dictionary. An
/// absent key, or one that is not a boolean, means unlocked.
fn screen_locked() -> Option<bool> {
    let session = CGSessionCopyCurrentDictionary()?;
    Some(bool_key(&session, SCREEN_IS_LOCKED_KEY).unwrap_or(false))
}

/// Boolean value of `key`, `None` when absent or not a boolean.
fn bool_key(session: &CFDictionary, key: &'static str) -> Option<bool> {
    // SAFETY: the session dictionary has `CFString` keys; its values are
    // only read as `CFType` and downcast below with a type check.
    let typed = unsafe { session.cast_unchecked::<CFString, CFType>() };
    let value = typed.get(&CFString::from_static_str(key))?;
    value.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T103: the real source gives a value, without hardware and without
    /// locking anything (a session is open while the tests run).
    #[test]
    fn the_real_source_reads_a_value() {
        assert!(MacIdle.supported());
        let reading = MacIdle.read();
        assert!(
            matches!(reading, IdleReading::Available { .. }),
            "{reading:?}"
        );
    }

    /// The lock key reads as a boolean; any other key as absent.
    #[test]
    fn the_session_dictionary_is_read() {
        let session = CGSessionCopyCurrentDictionary().expect("open session");
        assert_eq!(bool_key(&session, "NoSuchDisvoiceKey"), None);
        assert!(screen_locked().is_some());
    }
}
