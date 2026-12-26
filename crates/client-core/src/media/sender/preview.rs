//! Where a captured source pushes its images ([`FrameSink`], [`CameraSink`]). Before
//! "Share", they only go to the preview: nothing here knows an encoder nor
//! the session (F486). At the click, the source is plugged into the hub of the
//! outgoing video, which decides from then on.
//!
//! [`FrameSink`]: crate::media::FrameSink
//! [`CameraSink`]: crate::media::CameraSink

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use tokio::sync::watch;

use super::hub::{Hub, SourceNumber, Takeover};
use crate::media::traits::{Delivery, SourceEnd, SourceEnding};
use crate::media::{LatestFrame, VideoFrame};

/// Where the images of a source go.
#[derive(Debug)]
enum Stage {
    /// To the preview alone.
    Preview,
    /// To the outgoing video.
    Live {
        hub: Arc<Hub>,
        source: SourceNumber,
        /// Click of a camera: what it captured before is not sent.
        since: Option<Instant>,
    },
    /// Nowhere: the source may stop.
    Closed,
}

/// Says that a source ended, unless a first reason was given.
pub(super) fn set_once(ended: &watch::Sender<Option<SourceEnd>>, why: SourceEnd) {
    ended.send_if_modified(|said| {
        let first = said.is_none();
        said.get_or_insert(why);
        first
    });
}

/// Images of one source.
#[derive(Debug)]
pub(crate) struct Feed {
    stage: Mutex<Stage>,
    /// Last image before "Share".
    preview: watch::Sender<Option<Arc<VideoFrame>>>,
    ended: watch::Sender<Option<SourceEnd>>,
}

impl Feed {
    /// Source in preview.
    pub(crate) fn new() -> Self {
        Self {
            stage: Mutex::new(Stage::Preview),
            preview: watch::channel(None).0,
            ended: watch::channel(None).0,
        }
    }

    /// Image captured. The lock is only held to hand it over: no copy, no
    /// encoding.
    pub(crate) fn push(&self, frame: VideoFrame) -> Delivery {
        self.push_captured(frame, Instant::now())
    }

    /// Image captured at `captured`: a camera may deliver it later, after the
    /// click.
    pub(crate) fn push_captured(&self, frame: VideoFrame, captured: Instant) -> Delivery {
        match &*self.stage() {
            Stage::Preview => {
                self.preview.send_replace(Some(Arc::new(frame)));
                Delivery::Queued
            }
            Stage::Live { since, .. } if since.is_some_and(|since| captured < since) => {
                Delivery::Early
            }
            Stage::Live { hub, source, .. } => hub.push(*source, frame),
            Stage::Closed => Delivery::Closed,
        }
    }

    /// The source stopped by itself.
    pub(crate) fn end(&self, why: SourceEnd) {
        let stage = self.stage();
        set_once(&self.ended, why);
        if let Stage::Live { hub, source, .. } = &*stage {
            hub.end(*source, why);
        }
    }

    /// "Share": the source becomes the one of `hub`, whose previous source
    /// gives nothing any more. No image waits here but the last of the
    /// preview, the one under the user's eyes: it goes first, as a still
    /// window gives no other (F486).
    pub(crate) fn go_live(&self, hub: &Arc<Hub>, takeover: Takeover) {
        let first = |last: Option<Arc<VideoFrame>>| last.map(Arc::unwrap_or_clone);
        self.plug(hub, takeover, None, first);
    }

    /// "Share" on a camera: nothing it captured before this instant is sent
    /// (F486).
    pub(crate) fn go_live_from_now(&self, hub: &Arc<Hub>, takeover: Takeover) {
        self.plug(hub, takeover, Some(Instant::now()), |_| None);
    }

    fn plug(
        &self,
        hub: &Arc<Hub>,
        takeover: Takeover,
        since: Option<Instant>,
        first: impl FnOnce(Option<Arc<VideoFrame>>) -> Option<VideoFrame>,
    ) {
        let mut stage = self.stage();
        // The preview closes with the click.
        let first = first(self.preview.send_replace(None));
        let source = hub.take_over(first, takeover);
        let ended = *self.ended.borrow();
        if let Some(why) = ended {
            hub.end(source, why);
        }
        let hub = Arc::clone(hub);
        *stage = Stage::Live { hub, source, since };
    }

    /// Nothing is wanted from the source any more.
    pub(crate) fn close(&self) {
        *self.stage() = Stage::Closed;
    }

    /// Is nothing wanted from the source any more?
    pub(crate) fn is_closed(&self) -> bool {
        matches!(*self.stage(), Stage::Closed)
    }

    /// Last captured image, at the size that will be sent, until "Share".
    pub(crate) fn preview(&self) -> LatestFrame {
        self.preview.subscribe()
    }

    /// Says when and why the source stops by itself.
    pub(crate) fn ended(&self) -> SourceEnding {
        self.ended.subscribe()
    }

    fn stage(&self) -> MutexGuard<'_, Stage> {
        self.stage.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
