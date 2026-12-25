//! Cameras of Windows under the contract of `client-core`.

use std::sync::{Arc, Mutex, PoisonError};

use disvoice_client_core::media::{
    CameraAccess, CameraError, CameraKey, CameraList, CameraOption, CameraPermission, CameraSink,
    CameraSource, CameraSystem, CamerasChanged, CaptureRequest, MediaError,
};

use super::capture::Capture;
use super::devices::{self, Listed};
use super::follow::Follower;
use super::library::{Library, apart};

/// Page "Privacy & security, Camera" of the system's settings.
const SETTINGS_PAGE: &str = "ms-settings:privacy-webcam";

/// Cameras of this Windows; `None` without Media Foundation.
pub(crate) fn system() -> Option<Arc<dyn CameraSystem>> {
    match Library::load() {
        Ok(library) => Some(Arc::new(WindowsCameras {
            library,
            follower: Mutex::default(),
        })),
        Err(error) => {
            tracing::warn!("cameras unavailable: {error}");
            None
        }
    }
}

struct WindowsCameras {
    library: Library,
    follower: Mutex<Option<Follower>>,
}

impl CameraList for WindowsCameras {
    fn cameras(&self) -> Vec<CameraOption> {
        apart(self.library, devices::options).unwrap_or_else(|error| {
            tracing::warn!("cameras not listed: {error}");
            Vec::new()
        })
    }

    fn follow(&self, changed: CamerasChanged) {
        let follower = Follower::new(changed);
        let follower = follower
            .inspect_err(|error| tracing::warn!("changes of the cameras not followed: {error}"));
        *self.follower.lock().unwrap_or_else(PoisonError::into_inner) = follower.ok();
    }
}

impl CameraPermission for WindowsCameras {
    /// Nothing to ask the user: an opening says it if Windows refuses.
    fn access(&self) -> CameraAccess {
        CameraAccess::Granted
    }

    fn open_settings(&self) {
        crate::settings_page::open(SETTINGS_PAGE);
    }
}

impl CameraSystem for WindowsCameras {
    fn camera(&self, key: &CameraKey) -> Result<Box<dyn CameraSource>, MediaError> {
        let listed = Listed(key.clone());
        let found = apart(self.library, |session| listed.is_listed(session))?;
        if !found {
            return Err(CameraError::Gone.into());
        }
        Ok(Box::new(WindowsCamera {
            library: self.library,
            key: key.clone(),
            capture: None,
        }))
    }
}

/// One camera; films from its start to its drop, which waits until it is off.
struct WindowsCamera {
    library: Library,
    key: CameraKey,
    capture: Option<Capture>,
}

impl CameraSource for WindowsCamera {
    fn start(&mut self, request: CaptureRequest, sink: CameraSink) -> Result<(), MediaError> {
        // Opening lasts up to seconds; the main thread draws the interface.
        if std::thread::current().name() == Some("main") {
            let refused = "camera opened on the main thread";
            return Err(MediaError::Unavailable(refused.into()));
        }
        // It cannot be opened twice: a second start first ends the first.
        self.capture = None;
        let device = Listed(self.key.clone());
        self.capture = Some(Capture::open(self.library, device, request, sink)?);
        Ok(())
    }
}
