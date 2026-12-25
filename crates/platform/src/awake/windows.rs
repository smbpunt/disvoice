//! Power request of Windows: neither the display nor the computer, which
//! would turn it off, sleeps for lack of input. Compiled and tested by the CI
//! only.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use ::windows::Win32::Foundation::HANDLE;
use ::windows::Win32::System::Power::{
    POWER_REQUEST_TYPE, PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired,
    PowerRequestSystemRequired, PowerSetRequest,
};
use ::windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use ::windows::core::{Error, PWSTR};

use super::{REASON, Token};

/// `POWER_REQUEST_CONTEXT_VERSION`.
const CONTEXT_VERSION: u32 = 0;
/// What is asked for.
const KINDS: [POWER_REQUEST_TYPE; 2] = [PowerRequestDisplayRequired, PowerRequestSystemRequired];

/// A request held, cleared when dropped.
pub(super) struct PowerRequest(OwnedHandle);

impl PowerRequest {
    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}

impl Token for PowerRequest {
    type Error = Error;

    fn ask() -> Result<Self, Error> {
        let mut reason: Vec<u16> = REASON.encode_utf16().chain(Some(0)).collect();
        let context = REASON_CONTEXT {
            Version: CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(reason.as_mut_ptr()),
            },
        };
        // SAFETY: `context` and the zero-terminated string its flags announce
        // live for the whole call, which copies them.
        let handle = unsafe { PowerCreateRequest(&context) }?;
        // SAFETY: the handle has just been created, is valid, and is owned by
        // no one else.
        let request = Self(unsafe { OwnedHandle::from_raw_handle(handle.0) });
        for kind in KINDS {
            // SAFETY: valid handle of a power request, held by `request`.
            unsafe { PowerSetRequest(request.handle(), kind) }?;
        }
        Ok(request)
    }
}

impl Drop for PowerRequest {
    fn drop(&mut self) {
        for kind in KINDS {
            // SAFETY: valid handle of a power request, closed after this. A
            // kind that was not set is refused, without effect.
            if let Err(error) = unsafe { PowerClearRequest(self.handle(), kind) } {
                tracing::debug!("power request not cleared: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use disvoice_client_core::desktop::ScreenAwake;

    use super::super::Request;
    use super::*;

    /// F489: the system accepts the request, asked once, then lets it be
    /// cleared.
    #[test]
    fn the_request_is_accepted_once_then_cleared() {
        let screen = Request::<PowerRequest>::default();
        let held = || screen.held().as_ref().map(|request| request.handle());
        screen.hold();
        let handle = held().expect("accepted");
        screen.hold();
        assert_eq!(held(), Some(handle), "asked once");
        for kind in KINDS {
            // SAFETY: valid handle of a power request, held by `screen`.
            unsafe { PowerClearRequest(handle, kind) }.expect("was set");
        }
        screen.release();
        assert!(held().is_none());
    }
}
