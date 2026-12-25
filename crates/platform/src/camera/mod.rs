//! Cameras of the system (F449, F453, F471, F486), under the contract of
//! [`disvoice_client_core::media`]: [`CameraSystem`].
//!
//! - macOS: AVFoundation (`macos`).
//! - Windows: Media Foundation (`windows`), where it is installed.
//! - Elsewhere: none, and the client says so.
//!
//! What must be right without a camera is in pure functions, tested on every
//! system: which format is read (`format`), when an image was captured
//! (`instant`), and its colours (`matrix`).

#[cfg(any(target_os = "macos", windows, test))]
mod format;
#[cfg(any(target_os = "macos", windows, test))]
mod instant;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "macos", windows, test))]
mod matrix;
// Its pure rules are also tested everywhere.
#[cfg(any(windows, test))]
mod windows;

use std::sync::Arc;

use disvoice_client_core::media::CameraSystem;

/// Cameras of this system; `None` where Disvoice cannot film. Lists nothing
/// and turns nothing on by itself.
pub fn system() -> Option<Arc<dyn CameraSystem>> {
    #[cfg(target_os = "macos")]
    {
        Some(Arc::new(macos::MacCameras::default()))
    }
    #[cfg(windows)]
    {
        windows::system()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cameras_exist_where_they_are_implemented() {
        let implemented = cfg!(any(target_os = "macos", windows));
        assert_eq!(system().is_some(), implemented);
    }
}
