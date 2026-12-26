//! Border of the cameras with the system (F449, F453, F471, F486), implemented
//! by `crates/platform` and by the test fakes: which cameras there are, whether
//! the system allows them, how one is opened, and where its images arrive.

use std::sync::Arc;
use std::time::Instant;

use super::sender::Feed;
use super::{CaptureRequest, Delivery, MediaError, SourceEnd, VideoFrame};

/// Stable identifier of a camera, given by the system: the same from one
/// launch to the next, so that the camera chosen can be kept in the settings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CameraKey(Arc<str>);

impl CameraKey {
    /// Camera the system calls `id`.
    pub fn new(id: &str) -> Self {
        Self(id.into())
    }

    /// What the system calls it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Camera offered by the launcher: its name, and nothing it films (F453).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraOption {
    /// What [`CameraSystem::camera`] takes.
    pub key: CameraKey,
    /// Name given by the system.
    pub name: String,
}

/// Does the system let Disvoice film (F449)?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraAccess {
    /// Never asked: the first opening asks.
    NotAsked,
    /// Yes, or the system does not ask (Windows): an opening then says if it
    /// refuses ([`CameraError::Denied`]).
    Granted,
    /// No: only the settings of the system change that.
    Denied,
}

/// Why a camera does not open, each with its own message (F449).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CameraError {
    /// The system does not let Disvoice film.
    #[error("camera access denied")]
    Denied,
    /// Taken by another application.
    #[error("camera in use by another application")]
    Busy,
    /// Unplugged.
    #[error("camera gone")]
    Gone,
}

/// Where a [`CameraSource`] pushes its images. Never waits for the encoders,
/// like a [`super::FrameSink`].
#[derive(Debug, Clone)]
pub struct CameraSink {
    feed: Arc<Feed>,
}

impl CameraSink {
    /// Pushes an image captured at `captured`, as the system tells it: an
    /// image captured before "Share" is never sent, even if it arrives after
    /// (F486). A camera that does not know exactly gives an earlier instant,
    /// never a later one.
    pub fn push(&self, frame: VideoFrame, captured: Instant) -> Delivery {
        self.feed.push_captured(frame, captured)
    }

    /// The camera went away by itself (unplugged, taken by another
    /// application). Callable from any thread, without waiting.
    pub fn end(&self) {
        self.feed.end(SourceEnd::Interrupted);
    }

    /// Does nobody want this camera any more? An opening that waits, for the
    /// answer of the user for instance, then gives up without turning it on
    /// (F486).
    pub fn is_closed(&self) -> bool {
        self.feed.is_closed()
    }
}

/// Entry of a camera, and where its images arrive: the preview first.
pub(crate) fn camera_feed() -> (CameraSink, Arc<Feed>) {
    let feed = Arc::new(Feed::new());
    let sink = CameraSink {
        feed: Arc::clone(&feed),
    };
    (sink, feed)
}

/// Camera, chosen beforehand (F471). Opened by [`Self::start`] only, and
/// released before the end of its drop: its light goes out (F486). Never two
/// at once for one camera, which does not always open twice ([`super::Cameras`]
/// sees to it).
pub trait CameraSource: Send {
    /// Opens the camera, which pushes its images into `sink` from its own
    /// thread, until it is dropped. It is read in its smallest format that
    /// covers `request.max_size`, or in its largest one if none does, and its
    /// images are given at that size: the chain reduces them. They are never
    /// mirrored: only the display of one's own picture is. This is where the
    /// system asks the user for the access, if it never did (F449): may then
    /// last until the answer, or until [`CameraSink::is_closed`].
    fn start(&mut self, request: CaptureRequest, sink: CameraSink) -> Result<(), MediaError>;
}

/// Called when a camera comes or goes, from any thread.
pub type CamerasChanged = Box<dyn Fn() + Send + Sync>;

/// Cameras plugged in. Reading them turns none on and asks the user nothing
/// (F453).
pub trait CameraList {
    /// Cameras of the moment, in the order of the system.
    fn cameras(&self) -> Vec<CameraOption>;

    /// Calls `changed` each time [`Self::cameras`] may have changed, as long
    /// as this object lives; replaces the previous `changed`.
    fn follow(&self, changed: CamerasChanged);
}

/// Access to the cameras, granted by the user to the system (F449).
pub trait CameraPermission {
    /// Reads the access, without asking for it.
    fn access(&self) -> CameraAccess;

    /// Opens the page of the system's settings where it is granted.
    fn open_settings(&self);
}

/// Cameras of the system. Its methods may block: never called from a Tokio
/// task.
pub trait CameraSystem: CameraList + CameraPermission + Send + Sync {
    /// The camera `key`, not opened yet; an error if it is no longer there.
    fn camera(&self, key: &CameraKey) -> Result<Box<dyn CameraSource>, MediaError>;
}
