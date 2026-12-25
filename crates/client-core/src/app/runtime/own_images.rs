//! Images taken on this computer, prepared for the screen without going through
//! the server: the preview of the launcher (F480), my own share and my webcam
//! in the call (F459, F480). Prepared only while they are shown.

use std::sync::Arc;

use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::share_videos::{WatchedVideo, WatchedVideos};
use crate::media::{
    DisplayBuffers, LatestFrame, LatestPicture, MediaError, Picture, VideoCodecs, VideoFrame,
    VideoId, mirrored,
};

/// How they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Facing {
    /// As they are sent.
    AsSent,
    /// One's own camera, in a mirror (F480).
    Mirrored,
}

/// One of my videos: its images as they are taken, and how to show them.
pub(super) type OwnSource = (VideoId, LatestFrame, Facing);

/// Images being prepared, given up when dropped.
struct Shown {
    video: VideoId,
    frames: LatestFrame,
    pictures: LatestPicture,
    pump: JoinHandle<()>,
}

impl Shown {
    fn is(&self, (video, frames, _): &OwnSource) -> bool {
        self.video == *video && self.frames.same_channel(frames)
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.pump.abort();
    }
}

/// The videos of mine that are shown, and where the interface finds them.
pub(super) struct OwnImages {
    shown: Vec<Shown>,
    published: watch::Sender<Vec<WatchedVideo>>,
}

impl Default for OwnImages {
    fn default() -> Self {
        Self {
            shown: Vec::new(),
            published: watch::channel(Vec::new()).0,
        }
    }
}

impl OwnImages {
    /// The videos shown now.
    pub(super) fn videos(&self) -> WatchedVideos {
        self.published.subscribe()
    }

    /// Prepares the images of these sources from now on, and of no other, those
    /// of a camera in a mirror. The same ones go on undisturbed.
    pub(super) fn show(
        &mut self,
        sources: impl IntoIterator<Item = OwnSource>,
        codecs: &Arc<dyn VideoCodecs>,
    ) {
        let sources: Vec<_> = sources.into_iter().collect();
        let shown = self.shown.iter();
        if shown.len() == sources.len() && shown.zip(&sources).all(|(shown, new)| shown.is(new)) {
            return;
        }
        let mut before = std::mem::take(&mut self.shown);
        self.shown = Vec::with_capacity(sources.len());
        for source in sources {
            let same = before.iter().position(|shown| shown.is(&source));
            self.shown.push(match same {
                Some(index) => before.swap_remove(index),
                None => start(source, codecs),
            });
        }
        let videos = self.shown.iter().map(|shown| WatchedVideo {
            video: shown.video,
            pictures: shown.pictures.clone(),
        });
        self.published.send_replace(videos.collect());
    }
}

fn start((video, frames, facing): OwnSource, codecs: &Arc<dyn VideoCodecs>) -> Shown {
    let (sender, pictures) = watch::channel(None);
    let buffers = DisplayBuffers::new(Arc::clone(codecs));
    let pump = tokio::spawn(pump(frames.clone(), (buffers, facing), sender));
    Shown {
        video,
        frames,
        pictures,
        pump,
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

#[cfg(test)]
mod tests;
