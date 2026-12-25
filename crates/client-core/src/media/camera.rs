//! Border of the cameras with the system (F471, F486), implemented by
//! `crates/platform` and by the test fakes: which camera, how it is opened, and
//! where its images arrive.

use std::sync::Arc;
use std::time::Instant;

use super::sender::Feed;
use super::{CaptureRequest, Delivery, MediaError, VideoFrame};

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
        self.feed.end();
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
    /// mirrored: only the display of one's own picture is.
    fn start(&mut self, request: CaptureRequest, sink: CameraSink) -> Result<(), MediaError>;
}

/// Cameras of the system. Its methods may block: never called from a Tokio
/// task.
pub trait CameraSystem: Send + Sync {
    /// The camera `key`, not opened yet; an error if it is no longer there.
    fn camera(&self, key: &CameraKey) -> Result<Box<dyn CameraSource>, MediaError>;
}
