//! The `Disvoice` value of `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! (T116): the client's quoted path followed by [`ARGUMENT`]. Turned off in
//! the system's settings (Startup apps, Task Manager), the value stays and
//! Explorer marks it disabled under `StartupApproved\Run`: the box reads
//! both, and checking it again clears that mark.

use disvoice_client_core::desktop::{Autostart, AutostartError};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SAM_FLAGS, REG_SZ, RegCloseKey,
    RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

use super::{marked_off, run_command};

/// `Run` key of the session.
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Explorer's marks of the values of `Run` turned off by the user.
const APPROVED_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
/// Name of the client's value, in both keys.
const RUN_VALUE: PCWSTR = w!("Disvoice");

pub(super) struct RunKey;

fn failed(status: WIN32_ERROR) -> AutostartError {
    AutostartError::System(format!("Run key: {status:?}"))
}

/// The `Run` key, open; closed when dropped.
struct Opened(HKEY);

impl Opened {
    fn open(path: PCWSTR, access: REG_SAM_FLAGS) -> Result<Self, AutostartError> {
        let mut key = HKEY::default();
        // SAFETY: a static key path of the session; `key` is writable.
        let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, access, &mut key) };
        if status == ERROR_SUCCESS {
            Ok(Self(key))
        } else {
            Err(failed(status))
        }
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: the key opened by `open`, closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// The command that launches this copy of the client at session start.
fn command() -> Result<String, AutostartError> {
    let exe = std::env::current_exe().map_err(|error| AutostartError::System(error.to_string()))?;
    Ok(run_command(&exe))
}

impl Autostart for RunKey {
    fn available(&self) -> bool {
        true
    }

    /// Registered if the value exists and Explorer has not marked it
    /// disabled. The path is not compared.
    fn enabled(&self) -> Result<bool, AutostartError> {
        let key = Opened::open(RUN_KEY, KEY_QUERY_VALUE)?;
        // SAFETY: `key` is open for reading; size query only.
        let status = unsafe { RegQueryValueExW(key.0, RUN_VALUE, None, None, None, None) };
        match status {
            ERROR_SUCCESS => Ok(!turned_off()),
            ERROR_FILE_NOT_FOUND => Ok(false),
            other => Err(failed(other)),
        }
    }

    fn set(&self, on: bool) -> Result<(), AutostartError> {
        let key = Opened::open(RUN_KEY, KEY_SET_VALUE)?;
        clear_mark();
        let status = if on {
            let bytes: Vec<u8> = command()?
                .encode_utf16()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes)
                .collect();
            // SAFETY: `key` is open for writing; `bytes` is a
            // null-terminated UTF-16 string, as `REG_SZ` expects.
            unsafe { RegSetValueExW(key.0, RUN_VALUE, None, REG_SZ, Some(&bytes)) }
        } else {
            // SAFETY: `key` is open for writing.
            match unsafe { RegDeleteValueW(key.0, RUN_VALUE) } {
                ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                other => other,
            }
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(failed(status))
        }
    }
}

/// Whether Explorer marks the value disabled: the first byte of its mark
/// is odd (2 on, 3 off). No key or no mark: not turned off.
fn turned_off() -> bool {
    let Ok(key) = Opened::open(APPROVED_KEY, KEY_QUERY_VALUE) else {
        return false;
    };
    let mut mark = [0u8; 12];
    let mut size = mark.len() as u32;
    // SAFETY: `key` is open for reading; `mark` holds `size` bytes.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            RUN_VALUE,
            None,
            None,
            Some(mark.as_mut_ptr()),
            Some(&mut size),
        )
    };
    status == ERROR_SUCCESS && marked_off(&mark[..size as usize])
}

/// Removes Explorer's mark, so that the value written or removed next is
/// the whole truth. Missing key or mark: nothing to do.
fn clear_mark() {
    if let Ok(key) = Opened::open(APPROVED_KEY, KEY_SET_VALUE) {
        // SAFETY: `key` is open for writing.
        let _ = unsafe { RegDeleteValueW(key.0, RUN_VALUE) };
    }
}
