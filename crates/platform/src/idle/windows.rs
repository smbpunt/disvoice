//! Windows idle reading (T99): `GetLastInputInfo` and the lock state of the
//! session (`WTSSessionInfoEx`). Compiled and tested by the CI only.
//!
//! Windows has no pollable "screen asleep" read (only
//! `RegisterPowerSettingNotification`, which needs a window): a sleeping
//! screen reads as active there, and only the lock and the delay apply. No
//! permission is needed.

use ::windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory,
    WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use ::windows::Win32::System::SystemInformation::GetTickCount64;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use ::windows::core::PWSTR;
use disvoice_client_core::presence::{IdleReading, IdleSource};

use super::{idle_since, reading};

/// Idle source of Windows.
pub(crate) struct WindowsIdle;

impl IdleSource for WindowsIdle {
    fn supported(&self) -> bool {
        true
    }

    fn read(&self) -> IdleReading {
        // A sleeping screen is not read on Windows (T99, fallback X2).
        reading(idle_time(), session_locked(), false)
    }
}

/// Time since the last keyboard or mouse input of the session; `None` if
/// the system refuses.
fn idle_time() -> Option<std::time::Duration> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a valid, initialised `LASTINPUTINFO` with `cbSize`
    // set, living for the whole call.
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return None;
    }
    // SAFETY: no argument, no precondition.
    let now = unsafe { GetTickCount64() };
    Some(idle_since(now, info.dwTime))
}

/// Whether the session is locked; `None` if the query fails (the reading
/// then counts the session as unlocked). An unknown lock state
/// (`WTS_SESSIONSTATE_UNKNOWN`) reads as unlocked: the delay still applies.
fn session_locked() -> Option<bool> {
    let mut buffer = PWSTR::null();
    let mut bytes = 0u32;
    // SAFETY: both out-pointers are valid locals; on success the buffer is
    // allocated by WTS and freed below with `WTSFreeMemory`.
    unsafe {
        WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
    }
    .ok()?;
    if buffer.is_null() {
        return None;
    }
    let locked = (bytes as usize >= size_of::<WTSINFOEXW>()).then(|| {
        // SAFETY: the buffer holds at least one `WTSINFOEXW` (size checked
        // above), allocated by WTS with a suitable alignment.
        let info = unsafe { &*buffer.0.cast::<WTSINFOEXW>() };
        // Level 1 is the only level defined: checked before the union is read.
        (info.Level == 1).then(|| {
            // SAFETY: `Level == 1`, so `WTSInfoExLevel1` is the active field.
            let flags = unsafe { info.Data.WTSInfoExLevel1.SessionFlags };
            // `SessionFlags` is an `i32` holding a `WTS_SESSIONSTATE_*`
            // value; Windows 7 swaps lock and unlock, not a supported target.
            flags as u32 == WTS_SESSIONSTATE_LOCK
        })
    });
    // SAFETY: `buffer` was allocated by `WTSQuerySessionInformationW` and is
    // freed once; `info` above does not outlive the closure.
    unsafe { WTSFreeMemory(buffer.0.cast()) };
    locked.flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `GetLastInputInfo` answers, even on a CI runner, and the idle time is
    /// below the uptime (no wrap-around error).
    #[test]
    fn the_idle_time_is_read() {
        let idle = idle_time().expect("GetLastInputInfo answers");
        // SAFETY: no argument, no precondition.
        let uptime = std::time::Duration::from_millis(unsafe { GetTickCount64() });
        assert!(idle <= uptime, "{idle:?} > {uptime:?}");
        assert!(matches!(WindowsIdle.read(), IdleReading::Available { .. }));
        assert!(WindowsIdle.supported());
    }

    /// The lock state query runs without panicking; it may fail in a service
    /// session (CI), where the reading counts the session as unlocked.
    #[test]
    fn the_session_lock_query_runs() {
        let _locked = session_locked();
    }
}
