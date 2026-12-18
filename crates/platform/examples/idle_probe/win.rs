//! Windows probe: `GetLastInputInfo`, `GetTickCount64`, `WTSSessionInfoEx`.
//!
//! Compiled by the CI only. Windows has no pollable "display asleep" read
//! (only `RegisterPowerSettingNotification`, which needs a window or a
//! service): the probe reports it as not available.

use ::windows::Win32::System::RemoteDesktop::{
    WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNLOCK,
    WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSSessionInfoEx,
};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use ::windows::core::PWSTR;

use crate::{Probe, TimedRead};

// `Win32_System_SystemInformation` is not among the `windows` features of
// `crates/platform`: declared here rather than adding a feature.
// SAFETY: signature as in `kernel32.dll` (`ULONGLONG GetTickCount64(void)`).
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetTickCount64() -> u64;
}

pub(crate) struct WindowsProbe;

/// Lock state of the current session, as `WTSSessionInfoEx` gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lock {
    Locked,
    Unlocked,
    Unknown(i32),
}

impl Probe for WindowsProbe {
    fn name(&self) -> &'static str {
        "Windows"
    }

    fn preamble(&self) -> Vec<String> {
        vec!["permission: none needed (GetLastInputInfo, WTSQuerySessionInformationW)".into()]
    }

    fn idle_seconds(&self) -> Option<f64> {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is a valid, initialised `LASTINPUTINFO` with `cbSize` set.
        if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
            return None;
        }
        // SAFETY: no argument, no precondition.
        let now = unsafe { GetTickCount64() };
        // `dwTime` is a 32-bit tick count: compare on 32 bits so the
        // 49.7-day wrap-around does not give a huge idle time.
        let idle_ms = (now as u32).wrapping_sub(info.dwTime);
        Some(f64::from(idle_ms) / 1000.0)
    }

    fn session_state(&self) -> Vec<String> {
        vec![
            match session_lock() {
                Some(lock) => format!("WTSSessionInfoEx SessionFlags: {lock:?}"),
                None => "WTSSessionInfoEx: query failed".into(),
            },
            "display asleep: not available by polling on Windows".into(),
        ]
    }

    fn timed_state_reads(&self) -> Vec<TimedRead> {
        vec![("WTSQuerySessionInformationW(WTSSessionInfoEx)", || {
            session_lock().is_some()
        })]
    }
}

/// Reads the lock state of the current session.
fn session_lock() -> Option<Lock> {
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
    let lock = (bytes as usize >= size_of::<WTSINFOEXW>()).then(|| {
        // SAFETY: the buffer holds at least one `WTSINFOEXW` (size checked
        // above); level 1 is the only level defined, checked before the
        // union is read.
        let info = unsafe { &*buffer.0.cast::<WTSINFOEXW>() };
        if info.Level != 1 {
            return Lock::Unknown(-1);
        }
        // SAFETY: `Level == 1`, so `WTSInfoExLevel1` is the active field.
        let flags = unsafe { info.Data.WTSInfoExLevel1.SessionFlags };
        // Windows 7 / Server 2008 R2 swap the two values; not supported targets.
        match flags as u32 {
            WTS_SESSIONSTATE_LOCK => Lock::Locked,
            WTS_SESSIONSTATE_UNLOCK => Lock::Unlocked,
            _ => Lock::Unknown(flags),
        }
    });
    // SAFETY: `buffer` was allocated by `WTSQuerySessionInformationW`, and
    // `info` above does not outlive this call.
    unsafe { WTSFreeMemory(buffer.0.cast()) };
    lock
}
