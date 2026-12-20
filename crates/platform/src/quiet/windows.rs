//! Focus assist ("Do not disturb" on Windows 11), read from the WNF state
//! the shell publishes. Compiled and tested by the CI only.
//!
//! `NtQueryWnfStateData` is exported by `ntdll.dll`, which every process
//! has loaded for its whole life, but it is not documented: it is
//! resolved with `GetProcAddress` when the client starts, and without it
//! the mode is unavailable. The state holds a 32-bit profile: 0 off,
//! 1 priority only, 2 alarms only. No permission is needed.

use std::ffi::c_void;

use ::windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use ::windows::core::{s, w};
use disvoice_client_core::desktop::{QuietHours, QuietMode};

use super::mode_of;

/// `WNF_SHEL_QUIETHOURS_ACTIVE_PROFILE_CHANGED`: a `WNF_STATE_NAME`, two
/// 32-bit words (`0xA3BF1C75`, `0x0D83063E`) read as one little-endian
/// 64-bit value.
const QUIET_HOURS_PROFILE: u64 = 0x0D83_063E_A3BF_1C75;

/// `NTSTATUS NtQueryWnfStateData(PCWNF_STATE_NAME StateName,
/// PCWNF_TYPE_ID TypeId, const VOID *ExplicitScope, PWNF_CHANGE_STAMP
/// ChangeStamp, PVOID Buffer, PULONG BufferSize)`, as `ntdll.dll` exports
/// it.
type QueryFn = unsafe extern "system" fn(
    *const u64,
    *const c_void,
    *const c_void,
    *mut u32,
    *mut c_void,
    *mut u32,
) -> i32;

/// Reading of Focus assist through `ntdll.dll`.
pub(super) struct FocusAssist {
    query: QueryFn,
}

impl FocusAssist {
    /// Resolves `NtQueryWnfStateData`; `None` if this Windows lacks it.
    pub(super) fn open() -> Option<Self> {
        // SAFETY: `ntdll.dll` is mapped in every process and never
        // unloaded; the name is a static, zero-terminated wide string.
        let module = unsafe { GetModuleHandleW(w!("ntdll.dll")) }.ok()?;
        // SAFETY: valid module handle, static zero-terminated name.
        let address = unsafe { GetProcAddress(module, s!("NtQueryWnfStateData")) }?;
        // SAFETY: two function pointers of the same size; the signature is
        // that of the export, as `ntdll.dll` has kept it since Windows 8.
        // The pointer stays valid: `ntdll.dll` is never unloaded.
        let query = unsafe {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, QueryFn>(address)
        };
        Some(Self { query })
    }

    /// The profile published, `None` if the query fails or the state holds
    /// no profile (Focus assist never used).
    fn profile(&self) -> Option<u32> {
        let mut stamp = 0u32;
        let mut profile = 0u32;
        let mut size = size_of::<u32>() as u32;
        // SAFETY: the state name, the stamp, the buffer and its size are
        // valid locals for the whole call; the buffer holds `size` bytes,
        // and the system writes at most that many (it fails otherwise).
        // No type identifier and no explicit scope: the state of the
        // session's user.
        let status = unsafe {
            (self.query)(
                &QUIET_HOURS_PROFILE,
                std::ptr::null(),
                std::ptr::null(),
                &mut stamp,
                (&raw mut profile).cast(),
                &mut size,
            )
        };
        // A negative `NTSTATUS` is an error (the buffer too small among
        // them); a size below 4 bytes, no profile published yet.
        (status >= 0 && size as usize >= size_of::<u32>()).then_some(profile)
    }
}

impl QuietHours for FocusAssist {
    fn available(&self) -> bool {
        true
    }

    fn read(&self) -> QuietMode {
        mode_of(self.profile())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The function is found, and the query runs without panicking; on a
    /// CI runner, it may well read nothing.
    #[test]
    fn focus_assist_is_read() {
        let reading = FocusAssist::open().expect("NtQueryWnfStateData exported");
        assert!(reading.available());
        let _mode = reading.read();
    }
}
