//! COM kept for the life of the process.
//!
//! The `windows` crate remembers the address of each WinRT class it has used,
//! for ever. The multithreaded apartment ends with the last thread that entered
//! it (a codec, a capture, the toasts); COM then unloads the libraries of these
//! classes, and the next use of one jumps into unloaded code. The crate only
//! keeps the apartment when it finds none: not when it is lent by a thread that
//! is about to end.

use windows::Win32::System::Com::CoIncrementMTAUsage;

/// Keeps the multithreaded apartment, hence the libraries it loaded, until the
/// end of the process. To be called before entering this apartment, and before
/// using WinRT outside it; as often as needed, each call only counts one more
/// user.
pub(crate) fn keep_multithreaded() -> windows::core::Result<()> {
    // SAFETY: may be called from any thread, in an apartment or not. The cookie,
    // which would end this use, is dropped on purpose.
    unsafe { CoIncrementMTAUsage() }.map(|_| ())
}
