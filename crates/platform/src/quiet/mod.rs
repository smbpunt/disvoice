//! The system's "Do not disturb" mode (F344, F349): whether the system
//! holds back the notifications now, read on demand, without an observer
//! or a permission request.
//!
//! - Windows 10 and 11: the active profile of Focus assist ("Do not
//!   disturb" on Windows 11), as the shell publishes it in the WNF state
//!   `WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED`, read by
//!   `NtQueryWnfStateData` from `ntdll.dll`. Undocumented, but the only
//!   reading that follows the mode: `SHQueryUserNotificationState` does
//!   not tell Focus assist. The function is resolved at run time: should
//!   a later Windows drop it, the box is greyed instead of the client
//!   failing to start.
//! - macOS: the state of "Focus" is only told to an application with a
//!   dedicated entitlement and the user's authorization
//!   (`INFocusStatusCenter`): unavailable, the box greyed.
//! - Other systems: unavailable.
//!
//! A reading that fails counts as the mode off.

mod unavailable;
#[cfg(windows)]
mod windows;

use std::sync::Arc;

use disvoice_client_core::desktop::QuietHours;
#[cfg(any(windows, test))]
use disvoice_client_core::desktop::QuietMode;

/// The reading of this system; where the mode cannot be read, one that
/// says so and always reads "inactive".
pub fn system() -> Arc<dyn QuietHours> {
    #[cfg(windows)]
    {
        match windows::FocusAssist::open() {
            Some(reading) => Arc::new(reading),
            None => Arc::new(unavailable::Unavailable),
        }
    }
    #[cfg(not(windows))]
    {
        Arc::new(unavailable::Unavailable)
    }
}

/// The mode from the profile Windows publishes: none (never set), or 0,
/// is off; 1 (priority only) and 2 (alarms only) hold notifications
/// back.
#[cfg(any(windows, test))]
fn mode_of(profile: Option<u32>) -> QuietMode {
    match profile {
        None | Some(0) => QuietMode::Inactive,
        Some(_) => QuietMode::Active,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F344: off, unset or unreadable, the mode is inactive; any profile
    /// that holds notifications back makes it active.
    #[test]
    fn the_profile_gives_the_mode() {
        assert_eq!(mode_of(None), QuietMode::Inactive);
        assert_eq!(mode_of(Some(0)), QuietMode::Inactive);
        assert_eq!(mode_of(Some(1)), QuietMode::Active);
        assert_eq!(mode_of(Some(2)), QuietMode::Active);
    }

    /// The reading of this system answers without panicking; it is
    /// available on Windows only.
    #[test]
    fn this_system_reads() {
        let quiet = system();
        let _mode = quiet.read();
        if !cfg!(windows) {
            assert!(!quiet.available());
            assert_eq!(quiet.read(), QuietMode::Inactive);
        }
    }
}
