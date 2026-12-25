//! Why a camera does not open, or stops (F449).

use disvoice_client_core::media::{CameraError, MediaError};
use windows::Win32::Foundation::{
    E_ACCESSDENIED, ERROR_BUSY, ERROR_DEVICE_NOT_CONNECTED, ERROR_SHARING_VIOLATION,
};
use windows::Win32::Media::MediaFoundation::{
    MF_E_HW_MFT_FAILED_START_STREAMING, MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED,
    MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED,
};
use windows::core::{Error, HRESULT};

/// Failure of a camera.
pub(super) enum Failed {
    /// Error of the system, and what it stopped.
    System { step: &'static str, error: Error },
    /// Reason already known.
    Known(MediaError),
}

impl From<MediaError> for Failed {
    fn from(error: MediaError) -> Self {
        Self::Known(error)
    }
}

impl From<CameraError> for Failed {
    fn from(error: CameraError) -> Self {
        Self::Known(error.into())
    }
}

/// Failure of the system at `step`.
pub(super) fn at(step: &'static str) -> impl FnOnce(Error) -> Failed {
    move |error| Failed::System { step, error }
}

/// Reason the user can act on, among the errors of the system.
fn known(code: HRESULT) -> Option<CameraError> {
    if code == E_ACCESSDENIED {
        return Some(CameraError::Denied);
    }
    let busy = [
        MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED,
        // What a camera taken by another application most often gives.
        MF_E_HW_MFT_FAILED_START_STREAMING,
        ERROR_SHARING_VIOLATION.to_hresult(),
        ERROR_BUSY.to_hresult(),
    ];
    if busy.contains(&code) {
        return Some(CameraError::Busy);
    }
    let gone = [
        MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED,
        ERROR_DEVICE_NOT_CONNECTED.to_hresult(),
    ];
    gone.contains(&code).then_some(CameraError::Gone)
}

impl Failed {
    /// Error for the user; `is_present` says if the camera is still there, and
    /// is only called when the system does not say why it failed.
    pub(super) fn explain(self, is_present: impl FnOnce() -> bool) -> MediaError {
        let (step, error) = match self {
            Self::Known(error) => return error,
            Self::System { step, error } => (step, error),
        };
        tracing::info!("camera: {step}: {error}");
        if let Some(reason) = known(error.code()) {
            return reason.into();
        }
        if !is_present() {
            return CameraError::Gone.into();
        }
        MediaError::Unavailable(format!("{step}: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::E_FAIL;

    use super::*;

    /// F449: refused, taken and unplugged are told apart, by the error first.
    #[test]
    fn failures_are_told_apart() {
        let explain = |code: u32, present| {
            let error = Error::from_hresult(HRESULT(code as i32));
            match at("test")(error).explain(|| present) {
                MediaError::Camera(reason) => Some(reason),
                _ => None,
            }
        };
        assert_eq!(explain(0x8007_0005, true), Some(CameraError::Denied));
        assert_eq!(explain(0xC00D_3EA3, true), Some(CameraError::Busy));
        assert_eq!(explain(0xC00D_3704, true), Some(CameraError::Busy));
        assert_eq!(explain(0x8007_0020, true), Some(CameraError::Busy));
        assert_eq!(explain(0xC00D_3EA2, true), Some(CameraError::Gone));
        assert_eq!(explain(E_FAIL.0 as u32, false), Some(CameraError::Gone));
        assert_eq!(explain(E_FAIL.0 as u32, true), None);
    }
}
