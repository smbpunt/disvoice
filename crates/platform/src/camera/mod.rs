//! Cameras of the system (F449, F453, F471, F486), under the contract of
//! [`disvoice_client_core::media`]: [`CameraSystem`].
//!
//! - macOS: AVFoundation (`macos`).
//! - Elsewhere: none, and the client says so.
//!
//! What must be right without a camera is in pure functions, tested on every
//! system: which format is read (`format`), when an image was captured
//! (`instant`), and its colours (`matrix`).

#[cfg(any(target_os = "macos", test))]
mod format;
#[cfg(any(target_os = "macos", test))]
mod instant;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "macos", test))]
mod matrix;

use std::sync::Arc;

use disvoice_client_core::media::CameraSystem;

/// Cameras of this system; `None` where Disvoice cannot film. Lists nothing
/// and turns nothing on by itself.
pub fn system() -> Option<Arc<dyn CameraSystem>> {
    #[cfg(target_os = "macos")]
    {
        Some(Arc::new(macos::MacCameras::default()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cameras_exist_where_they_are_implemented() {
        assert_eq!(system().is_some(), cfg!(target_os = "macos"));
    }
}
