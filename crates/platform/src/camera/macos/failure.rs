//! Why a camera does not open, or stops (F449).

use disvoice_client_core::media::{CameraError, MediaError};
use objc2_av_foundation::{AVCaptureDevice, AVError};
use objc2_foundation::NSError;

/// Reason the user can act on, among the errors of AVFoundation.
fn known(code: AVError) -> Option<CameraError> {
    match code {
        AVError::ApplicationIsNotAuthorizedToUseDevice => Some(CameraError::Denied),
        AVError::DeviceAlreadyUsedByAnotherSession
        | AVError::DeviceInUseByAnotherApplication
        | AVError::DeviceLockedForConfigurationByAnotherProcess => Some(CameraError::Busy),
        AVError::DeviceWasDisconnected | AVError::DeviceNotConnected => Some(CameraError::Gone),
        _ => None,
    }
}

/// Error of AVFoundation on `device`. When it says nothing useful, the state of
/// the camera does: macOS lets several applications film with the same one, so
/// "used elsewhere" only explains an opening that failed.
pub(super) fn opening(device: &AVCaptureDevice, step: &str, error: Option<&NSError>) -> MediaError {
    // SAFETY: reads two properties of a live object.
    let (connected, used) = unsafe { (device.isConnected(), device.isInUseByAnotherApplication()) };
    let code = error.map(|error| AVError(error.code()));
    if let Some(reason) = reason(code, connected, used) {
        tracing::info!("camera: {step}: {code:?}, {reason}");
        return reason.into();
    }
    MediaError::Unavailable(match error {
        Some(error) => format!("{step}: {}", error.localizedDescription()),
        None => step.to_owned(),
    })
}

fn reason(code: Option<AVError>, connected: bool, used: bool) -> Option<CameraError> {
    if let Some(reason) = code.and_then(known) {
        return Some(reason);
    }
    if !connected {
        return Some(CameraError::Gone);
    }
    used.then_some(CameraError::Busy)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F449: refused, taken and unplugged are told apart, by the error first.
    #[test]
    fn failures_are_told_apart() {
        let cases = [
            (-11852, true, true, Some(CameraError::Denied)),
            (-11815, true, false, Some(CameraError::Busy)),
            (-11804, true, false, Some(CameraError::Busy)),
            (-11817, true, false, Some(CameraError::Busy)),
            (-11808, true, true, Some(CameraError::Gone)),
            (-11814, true, false, Some(CameraError::Gone)),
            (-11800, false, false, Some(CameraError::Gone)),
            (-11800, true, true, Some(CameraError::Busy)),
            (-11800, true, false, None),
        ];
        for (code, connected, used, expected) in cases {
            let found = reason(Some(AVError(code)), connected, used);
            assert_eq!(found, expected, "{code}");
        }
        assert_eq!(reason(None, true, false), None);
        assert_eq!(reason(None, true, true), Some(CameraError::Busy));
    }
}
