//! Cameras of macOS, through AVFoundation. Works from the oldest macOS the
//! client runs on (11): no symbol of a later one is linked, or the client
//! would not start there.
//!
//! Listing (`list`) and reading the access (`access`) turn nothing on and ask
//! nothing. Only [`CameraSource::start`] does: it asks for the access if it
//! was never asked, then opens the camera (`capture`), never on the main
//! thread.

mod access;
mod capture;
mod failure;
mod list;
mod observers;
mod receiver;

use std::sync::{Mutex, PoisonError};

use disvoice_client_core::media::{
    CameraAccess, CameraError, CameraKey, CameraList, CameraOption, CameraPermission, CameraSink,
    CameraSource, CameraSystem, CamerasChanged, CaptureRequest, MediaError,
};
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;

use capture::Capture;
use observers::Observers;

/// Page "Privacy & Security, Camera" of the system's settings.
const SETTINGS_PAGE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera";

/// Cameras of macOS.
#[derive(Default)]
pub(super) struct MacCameras {
    follower: Mutex<Option<Observers>>,
}

impl CameraList for MacCameras {
    fn cameras(&self) -> Vec<CameraOption> {
        autoreleasepool(|_| list::options())
    }

    fn follow(&self, changed: CamerasChanged) {
        let follower = autoreleasepool(|_| list::follow(changed));
        *self.follower.lock().unwrap_or_else(PoisonError::into_inner) = Some(follower);
    }
}

impl CameraPermission for MacCameras {
    fn access(&self) -> CameraAccess {
        autoreleasepool(|_| access::read())
    }

    fn open_settings(&self) {
        crate::settings_page::open(SETTINGS_PAGE);
    }
}

impl CameraSystem for MacCameras {
    fn camera(&self, key: &CameraKey) -> Result<Box<dyn CameraSource>, MediaError> {
        autoreleasepool(|_| list::find(key)).ok_or(CameraError::Gone)?;
        Ok(Box::new(MacCamera {
            key: key.clone(),
            capture: None,
        }))
    }
}

/// One camera; films from its start to its drop.
struct MacCamera {
    key: CameraKey,
    capture: Option<Capture>,
}

impl CameraSource for MacCamera {
    fn start(&mut self, request: CaptureRequest, sink: CameraSink) -> Result<(), MediaError> {
        // Opening lasts hundreds of milliseconds, and may wait for the user.
        if MainThreadMarker::new().is_some() {
            let refused = "camera opened on the main thread";
            return Err(MediaError::Unavailable(refused.into()));
        }
        // It cannot be opened twice: a second start first ends the first.
        self.release();
        self.capture = autoreleasepool(|_| {
            access::obtain(&sink)?;
            // Read again: it may have been unplugged during the question.
            let device = list::find(&self.key).ok_or(CameraError::Gone)?;
            Capture::open(&device, request, sink).map(Some)
        })?;
        Ok(())
    }
}

impl MacCamera {
    /// Turns the camera off, and waits for it.
    fn release(&mut self) {
        autoreleasepool(|_| self.capture = None);
    }
}

impl Drop for MacCamera {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F453: the list, its changes and the access are read without asking the
    /// user anything. No camera is opened here.
    #[test]
    fn listing_the_cameras_leaves_the_access_as_it_was() {
        let system = MacCameras::default();
        let access = system.access();
        system.follow(Box::new(|| {}));
        for camera in system.cameras() {
            assert!(!camera.key.as_str().is_empty());
            assert!(system.camera(&camera.key).is_ok());
        }
        assert_eq!(system.access(), access);
    }

    #[test]
    fn a_camera_that_is_not_there_is_gone() {
        let refused = MacCameras::default().camera(&CameraKey::new("no such camera"));
        let error = refused.err();
        assert!(matches!(error, Some(MediaError::Camera(CameraError::Gone))));
    }
}
