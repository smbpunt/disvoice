//! Cameras as they are used here: one capture at most for each, for its
//! preview then for the channel, released as soon as nothing uses it any more
//! (F486). An opening given up on the way leaves no camera on.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use disvoice_protocol::{WEBCAM_FRAME_RATE, WebcamDefinition};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard, watch};

use super::preview::Feed;
use super::release;
use crate::media::camera::{CameraKey, CameraSink, CameraSource, CameraSystem, camera_feed};
use crate::media::{CaptureRequest, FrameSize, LatestFrame, MediaError};

/// Right to open a camera: held until it is released, so that a second opening
/// waits for the end of the first.
type Lease = OwnedMutexGuard<()>;

/// The cameras of the system, each opened once at a time.
#[derive(Clone)]
pub struct Cameras {
    system: Arc<dyn CameraSystem>,
    leases: Arc<Mutex<HashMap<CameraKey, Arc<AsyncMutex<()>>>>>,
}

impl Cameras {
    /// Cameras of `system`.
    pub fn new(system: Arc<dyn CameraSystem>) -> Self {
        Self {
            system,
            leases: Arc::default(),
        }
    }

    /// Opens a camera in preview, outside Tokio tasks (the system may take its
    /// time), once whoever used it has released it. Dropped before its end,
    /// this future leaves the camera off.
    pub async fn open(
        &self,
        key: &CameraKey,
        definition: WebcamDefinition,
    ) -> Result<OpenCamera, MediaError> {
        let lease = self.lease(key).lock_owned().await;
        let (system, key) = (Arc::clone(&self.system), key.clone());
        let (sink, feed) = camera_feed();
        // Closes the entry with this future: the thread may start after that,
        // or wait for the answer of the user (F449).
        let mut interest = Interest(Some(Arc::clone(&feed)));
        let opened = tokio::task::spawn_blocking(move || {
            if sink.is_closed() {
                return Err(MediaError::Stopped);
            }
            OpenCamera::start(system.as_ref(), key, definition, lease, (sink, feed))
        })
        .await;
        interest.0 = None;
        opened.map_err(|_| MediaError::Stopped)?
    }

    /// Reads an open camera in another definition. It cannot be opened twice:
    /// it is released first, and the setting it had comes back if it refuses
    /// the new one (F456). Dropped before its end, this future leaves the
    /// camera off.
    pub async fn retune(&self, camera: OpenCamera, definition: WebcamDefinition) -> Retuned {
        let (key, previous) = (camera.key.clone(), camera.definition);
        camera.close().await;
        let error = match self.open(&key, definition).await {
            Ok(camera) => return Retuned::Applied(camera),
            Err(error) => error,
        };
        match self.open(&key, previous).await {
            Ok(camera) => Retuned::Kept(camera, error),
            Err(_) => Retuned::Lost(error),
        }
    }

    /// Waits for every camera to be released: none is being used any more.
    pub async fn released(&self) {
        for lease in self.known_leases() {
            drop(lease.lock().await);
        }
    }

    fn known_leases(&self) -> Vec<Arc<AsyncMutex<()>>> {
        let leases = self.leases.lock().unwrap_or_else(PoisonError::into_inner);
        leases.values().cloned().collect()
    }

    fn lease(&self, key: &CameraKey) -> Arc<AsyncMutex<()>> {
        let mut leases = self.leases.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(leases.entry(key.clone()).or_default())
    }
}

/// Opening someone waits for: dropped before its end, it closes the entry of
/// the camera, which then gives up.
struct Interest(Option<Arc<Feed>>);

impl Drop for Interest {
    fn drop(&mut self) {
        if let Some(feed) = self.0.take() {
            feed.close();
        }
    }
}

/// What became of a camera asked for another definition.
#[derive(Debug)]
pub enum Retuned {
    /// It films in the new one.
    Applied(OpenCamera),
    /// It refused the new one, and films in the previous one again.
    Kept(OpenCamera, MediaError),
    /// It does not open any more.
    Lost(MediaError),
}

/// Camera that films. Its images only go to its preview until "Share".
/// Dropped, it is released.
pub struct OpenCamera {
    key: CameraKey,
    definition: WebcamDefinition,
    pub(super) feed: Arc<Feed>,
    /// `None` once released. The camera first, then the right to open it.
    capture: Option<(Box<dyn CameraSource>, Lease)>,
}

impl OpenCamera {
    fn start(
        system: &dyn CameraSystem,
        key: CameraKey,
        definition: WebcamDefinition,
        lease: Lease,
        (sink, feed): (CameraSink, Arc<Feed>),
    ) -> Result<Self, MediaError> {
        let mut source = system.camera(&key)?;
        let request = CaptureRequest {
            max_size: FrameSize::of(definition.get()),
            frame_rate: WEBCAM_FRAME_RATE,
        };
        source.start(request, sink)?;
        Ok(Self {
            key,
            definition,
            feed,
            capture: Some((source, lease)),
        })
    }

    /// Which camera.
    pub fn key(&self) -> &CameraKey {
        &self.key
    }

    /// Definition it was opened for.
    pub fn definition(&self) -> WebcamDefinition {
        self.definition
    }

    /// Last captured image, until "Share": the preview of the launcher.
    pub fn preview(&self) -> LatestFrame {
        self.feed.preview()
    }

    /// Becomes `true` if the camera goes away by itself.
    pub fn ended(&self) -> watch::Receiver<bool> {
        self.feed.ended()
    }

    /// Releases the camera, and waits for its light to go out without blocking
    /// the calling task.
    pub async fn close(mut self) {
        self.feed.close();
        let capture = self.capture.take();
        if tokio::task::spawn_blocking(move || drop(capture))
            .await
            .is_err()
        {
            tracing::warn!("releasing a camera interrupted");
        }
    }
}

impl Drop for OpenCamera {
    fn drop(&mut self) {
        if let Some(capture) = self.capture.take() {
            self.feed.close();
            release(capture);
        }
    }
}

impl std::fmt::Debug for OpenCamera {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OpenCamera")
            .field("definition", &self.definition)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Cameras {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Cameras").finish_non_exhaustive()
    }
}
