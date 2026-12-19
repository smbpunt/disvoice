//! `SMAppService.mainApp` (macOS 13 and later, T116) and the launch Apple
//! event. The service needs the application bundle: outside it (`cargo
//! run`), the setting is unavailable.

use disvoice_client_core::desktop::{Autostart, AutostartError};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::{NSBundle, NSError};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

/// Four-character codes of the Apple events, as `FourCharCode`.
const fn code(text: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*text)
}

/// `kAEOpenApplication`: the event that launched the application.
const OPEN_APPLICATION: u32 = code(b"oapp");
/// `keyAEPropData`: the parameter that tells how.
const PROP_DATA: u32 = code(b"prdt");
/// `keyAELaunchedAsLogInItem`: launched by the session.
const LAUNCHED_AS_LOGIN_ITEM: u32 = code(b"lgit");

pub(super) struct LoginItem;

impl LoginItem {
    /// The service, where the system has it and the client is a bundle.
    fn service() -> Result<Retained<SMAppService>, AutostartError> {
        let bundled = NSBundle::mainBundle().bundleIdentifier().is_some();
        if !bundled || AnyClass::get(c"SMAppService").is_none() {
            return Err(AutostartError::Unavailable);
        }
        // SAFETY: class method without argument; the class exists (macOS 13
        // and later, checked above).
        Ok(unsafe { SMAppService::mainAppService() })
    }
}

fn refused(error: Retained<NSError>) -> AutostartError {
    AutostartError::System(error.localizedDescription().to_string())
}

impl Autostart for LoginItem {
    fn available(&self) -> bool {
        Self::service().is_ok()
    }

    fn enabled(&self) -> Result<bool, AutostartError> {
        let service = Self::service()?;
        // SAFETY: `service` is a valid `SMAppService`.
        let status = unsafe { service.status() };
        // Waiting for the user's approval in the system's settings counts
        // as not launched: the box says what will happen at the next
        // session.
        Ok(status == SMAppServiceStatus::Enabled)
    }

    fn set(&self, on: bool) -> Result<(), AutostartError> {
        let service = Self::service()?;
        // SAFETY: `service` is a valid `SMAppService`; registering twice or
        // removing what is not registered only fails.
        let result = unsafe {
            if on {
                service.registerAndReturnError()
            } else {
                service.unregisterAndReturnError()
            }
        };
        result.map_err(refused)
    }
}

/// Whether the event being handled is the launch by the session. Read
/// while the application finishes launching: later, there is no current
/// event, and the answer is `false`.
pub(super) fn launched_at_login() -> bool {
    let Some(class) = AnyClass::get(c"NSAppleEventManager") else {
        return false;
    };
    // SAFETY: `sharedAppleEventManager` takes no argument and returns the
    // shared manager.
    let manager: *mut AnyObject = unsafe { msg_send![class, sharedAppleEventManager] };
    // SAFETY: `manager` is nil or the shared manager, alive for the run.
    let Some(manager) = (unsafe { manager.as_ref() }) else {
        return false;
    };
    // SAFETY: `currentAppleEvent` returns the event being handled, or nil.
    let event: *mut AnyObject = unsafe { msg_send![manager, currentAppleEvent] };
    // SAFETY: `event` is nil or an `NSAppleEventDescriptor` kept alive by
    // the manager while it is handled (this call).
    let Some(event) = (unsafe { event.as_ref() }) else {
        return false;
    };
    // SAFETY: `eventID` returns the `AEEventID` (`FourCharCode`) of the
    // event.
    let id: u32 = unsafe { msg_send![event, eventID] };
    if id != OPEN_APPLICATION {
        return false;
    }
    // SAFETY: `paramDescriptorForKeyword:` takes an `AEKeyword`
    // (`FourCharCode`) and returns the parameter, or nil.
    let data: *mut AnyObject = unsafe { msg_send![event, paramDescriptorForKeyword: PROP_DATA] };
    // SAFETY: `data` is nil or a descriptor owned by `event`.
    let Some(data) = (unsafe { data.as_ref() }) else {
        return false;
    };
    // SAFETY: `enumCodeValue` returns the descriptor's value as an
    // `OSType` (`FourCharCode`), 0 if it is not an enumeration.
    let value: u32 = unsafe { msg_send![data, enumCodeValue] };
    value == LAUNCHED_AS_LOGIN_ITEM
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The codes of `AEDataModel.h` and `AERegistry.h`.
    #[test]
    fn the_apple_event_codes_are_those_of_the_system() {
        assert_eq!(OPEN_APPLICATION, 0x6F61_7070);
        assert_eq!(PROP_DATA, 0x7072_6474);
        assert_eq!(LAUNCHED_AS_LOGIN_ITEM, 0x6C67_6974);
    }

    /// Outside an application bundle (the tests), the setting is
    /// unavailable and nothing is registered.
    #[test]
    fn outside_a_bundle_the_launch_at_login_is_unavailable() {
        assert!(!LoginItem.available());
        assert_eq!(LoginItem.enabled(), Err(AutostartError::Unavailable));
    }
}
