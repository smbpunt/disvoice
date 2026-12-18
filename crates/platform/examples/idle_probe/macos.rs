//! macOS probe: CoreGraphics event source, session dictionary, display.

use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CFType};
use objc2_core_graphics::{
    CGDisplayIsAsleep, CGEventSource, CGEventSourceStateID, CGEventType, CGMainDisplayID,
    CGPreflightListenEventAccess, CGSessionCopyCurrentDictionary,
};

use crate::{Probe, TimedRead};

/// `kCGAnyInputEventType` (`~0`), not exported by `objc2-core-graphics`.
const ANY_INPUT_EVENT: CGEventType = CGEventType(u32::MAX);
/// Present and true while the screen is locked; absent otherwise.
const SCREEN_IS_LOCKED_KEY: &str = "CGSSessionScreenIsLocked";
/// `kCGSessionOnConsoleKey`: the session owns the console (fast user switching).
const ON_CONSOLE_KEY: &str = "kCGSSessionOnConsoleKey";

pub(crate) struct MacProbe;

impl Probe for MacProbe {
    fn name(&self) -> &'static str {
        "macOS"
    }

    fn preamble(&self) -> Vec<String> {
        vec![format!(
            "permission 'Input Monitoring' (CGPreflightListenEventAccess): {}",
            if CGPreflightListenEventAccess() {
                "granted"
            } else {
                "not granted"
            }
        )]
    }

    fn idle_seconds(&self) -> Option<f64> {
        let seconds = CGEventSource::seconds_since_last_event_type(
            CGEventSourceStateID::CombinedSessionState,
            ANY_INPUT_EVENT,
        );
        seconds.is_finite().then_some(seconds)
    }

    fn session_state(&self) -> Vec<String> {
        let Some(session) = CGSessionCopyCurrentDictionary() else {
            return vec!["CGSessionCopyCurrentDictionary: none (no window server session)".into()];
        };
        // SAFETY: the session dictionary has `CFString` keys; values are only
        // read as `CFType` and downcast with a type check.
        let typed = unsafe { session.cast_unchecked::<CFString, CFType>() };
        // Key names only: some values (user name, UID) are personal.
        let keys: Vec<String> = typed.to_vecs().0.iter().map(|k| k.to_string()).collect();
        vec![
            format!("session keys: {}", keys.join(", ")),
            format!(
                "{SCREEN_IS_LOCKED_KEY}: {}",
                describe(bool_key(&session, SCREEN_IS_LOCKED_KEY))
            ),
            format!(
                "{ON_CONSOLE_KEY}: {}",
                describe(bool_key(&session, ON_CONSOLE_KEY))
            ),
            format!(
                "CGDisplayIsAsleep(main): {}",
                CGDisplayIsAsleep(CGMainDisplayID())
            ),
        ]
    }

    fn timed_state_reads(&self) -> Vec<TimedRead> {
        vec![
            (
                "session_screen_locked (copy dictionary + key)",
                screen_locked_read,
            ),
            ("CGDisplayIsAsleep(CGMainDisplayID())", display_asleep_read),
        ]
    }
}

/// One full lock read, as the client would do it: copy the dictionary, look up the key.
fn screen_locked_read() -> bool {
    let Some(session) = CGSessionCopyCurrentDictionary() else {
        return false;
    };
    // Absent key = unlocked: the read itself succeeded.
    let _locked = bool_key(&session, SCREEN_IS_LOCKED_KEY).unwrap_or(false);
    true
}

fn display_asleep_read() -> bool {
    let _asleep = CGDisplayIsAsleep(CGMainDisplayID());
    true
}

/// Boolean value of `key`, `None` when absent or not a boolean.
fn bool_key(
    session: &CFRetained<objc2_core_foundation::CFDictionary>,
    key: &'static str,
) -> Option<bool> {
    // SAFETY: as in `session_state`: `CFString` keys, values downcast below.
    let typed = unsafe { session.cast_unchecked::<CFString, CFType>() };
    let value = typed.get(&CFString::from_static_str(key))?;
    value.downcast_ref::<CFBoolean>().map(CFBoolean::as_bool)
}

fn describe(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "true",
        Some(false) => "false",
        None => "absent",
    }
}
