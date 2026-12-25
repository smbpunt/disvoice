//! Images taken on this computer, prepared for the screen without going through
//! the server: the preview of the launcher (F480) and my own share in the call
//! (F459). Prepared only while they are shown.

use std::sync::Arc;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::share_videos::{WatchedVideo, WatchedVideos};
use crate::media::{
    DisplayBuffers, LatestFrame, MediaError, Picture, VideoCodecs, VideoFrame, VideoId, mirrored,
};

/// How they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Facing {
    /// As they are sent.
    AsSent,
    /// One's own camera, in a mirror (F480).
    Mirrored,
}

/// Images being prepared, given up when dropped.
struct Shown {
    video: VideoId,
    frames: LatestFrame,
    pump: JoinHandle<()>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.pump.abort();
    }
}

/// One video of mine at most, and where the interface finds it.
pub(super) struct OwnImages {
    shown: Option<Shown>,
    published: watch::Sender<Vec<WatchedVideo>>,
}

impl Default for OwnImages {
    fn default() -> Self {
        Self {
            shown: None,
            published: watch::channel(Vec::new()).0,
        }
    }
}

impl OwnImages {
    /// The video, when there is one: this one alone.
    pub(super) fn videos(&self) -> WatchedVideos {
        self.published.subscribe()
    }

    /// Prepares the images of `source` from now on, those of a camera in a
    /// mirror. The same ones go on undisturbed.
    pub(super) fn show(
        &mut self,
        source: Option<(VideoId, LatestFrame, Facing)>,
        codecs: &Arc<dyn VideoCodecs>,
    ) {
        let same = match (&self.shown, &source) {
            (Some(shown), Some((video, frames, _))) => {
                shown.video == *video && shown.frames.same_channel(frames)
            }
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if same {
            return;
        }
        self.shown = None;
        let Some((video, frames, facing)) = source else {
            self.published.send_replace(Vec::new());
            return;
        };
        let (sender, pictures) = watch::channel(None);
        let buffers = DisplayBuffers::new(Arc::clone(codecs));
        let pump = tokio::spawn(pump(frames.clone(), (buffers, facing), sender));
        self.shown = Some(Shown {
            video,
            frames,
            pump,
        });
        self.published
            .send_replace(vec![WatchedVideo { video, pictures }]);
    }
}

/// Prepares each image for the screen: the last one, those in between are
/// skipped. The image captured itself is not touched.
async fn pump(
    mut frames: LatestFrame,
    (mut buffers, facing): (DisplayBuffers, Facing),
    pictures: watch::Sender<Option<Picture>>,
) {
    loop {
        // `None` again once the source is shared: the last image stays.
        let frame = frames.borrow_and_update().clone();
        if let Some(frame) = frame {
            let prepared = tokio::task::spawn_blocking(move || {
                let picture = prepare(&mut buffers, &frame, facing);
                (buffers, picture)
            });
            let Ok((back, picture)) = prepared.await else {
                return;
            };
            buffers = back;
            match picture {
                Ok(picture) => {
                    pictures.send_replace(Some(picture));
                }
                Err(error) => tracing::warn!("own image not shown: {error}"),
            }
        }
        if frames.changed().await.is_err() {
            return;
        }
    }
}

fn prepare(
    buffers: &mut DisplayBuffers,
    frame: &VideoFrame,
    facing: Facing,
) -> Result<Picture, MediaError> {
    buffers.prepare(match facing {
        Facing::AsSent => frame.clone(),
        Facing::Mirrored => mirrored(frame)?,
    })
}
