//! What the engine keeps doing for the open launcher ([`LauncherNeeds`]): the
//! screens and windows listed and drawn every 3 seconds (F452), the cameras
//! there are (F453), and the image of the preview, prepared for the interface
//! (F480). It all stops as soon as the model no longer needs it. Everything
//! that blocks runs outside the engine.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use disvoice_protocol::{ShareSource, UserId};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::share::{ShareDriver, Wake};
use super::share_videos::{WatchedVideo, WatchedVideos};
use crate::app::model::{LauncherEvent, LauncherNeeds, Previewed};
use crate::media::{
    CameraAccess, CameraOption, CameraSystem, DisplayBuffers, LatestFrame, MediaError, Picture,
    SourceKey, SourceOption, SourcePicker, SourcePicture, VideoCodecs, VideoFrame, VideoId,
    mirrored,
};

/// Time between two readings of the screens and windows shown (F452).
const REFRESH: Duration = Duration::from_secs(3);

/// What wakes the chain for the launcher.
pub(super) enum LauncherWake {
    /// Sources listed by the refresh of this number.
    Listed(u64, Option<Vec<SourceOption>>),
    /// Picture of one of them.
    Pictured(u64, SourceKey, SourcePicture),
    /// Cameras there are, by the reading of this number.
    Cameras(u64, Vec<CameraOption>, CameraAccess),
    /// A camera came or went.
    CamerasChanged,
    /// The source of the preview went away.
    SourceEnded,
}

/// Work outside the engine, given up when dropped.
struct Task {
    turn: u64,
    handle: JoinHandle<()>,
}

impl Drop for Task {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

/// How the images of the preview are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Facing {
    /// As they are sent.
    AsSent,
    /// One's own camera, in a mirror (F480).
    Mirrored,
}

/// Image of the preview being prepared for the interface.
struct Preview {
    video: VideoId,
    frames: LatestFrame,
    _pump: Task,
}

/// Work in progress for the launcher.
pub(super) struct LauncherDriver {
    inbox: mpsc::UnboundedSender<Wake>,
    turn: u64,
    /// Kind of sources being refreshed, and their refresh.
    refresh: Option<(ShareSource, Task)>,
    reading: Option<Task>,
    /// The system already tells when a camera comes or goes: set by the
    /// reading that asked for it, which may be given up before it runs.
    following: Arc<AtomicBool>,
    preview: Option<Preview>,
    shown: watch::Sender<Vec<WatchedVideo>>,
}

impl LauncherDriver {
    pub(super) fn new(inbox: mpsc::UnboundedSender<Wake>) -> Self {
        Self {
            inbox,
            turn: 0,
            refresh: None,
            reading: None,
            following: Arc::default(),
            preview: None,
            shown: watch::channel(Vec::new()).0,
        }
    }

    /// The preview, when there is one: this video alone.
    pub(super) fn preview(&self) -> WatchedVideos {
        self.shown.subscribe()
    }

    fn spawn<F>(&mut self, work: impl FnOnce(u64, mpsc::UnboundedSender<Wake>) -> F) -> Task
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.turn += 1;
        Task {
            turn: self.turn,
            handle: tokio::spawn(work(self.turn, self.inbox.clone())),
        }
    }

    fn refresh(&mut self, picker: Arc<dyn SourcePicker>, wanted: Option<ShareSource>) {
        let current = self.refresh.as_ref().map(|(kind, _)| *kind);
        if current == wanted {
            return;
        }
        self.refresh = None;
        if let Some(kind) = wanted {
            let task = self.spawn(|turn, inbox| refresh(picker, kind, (turn, inbox)));
            self.refresh = Some((kind, task));
        }
    }

    /// Reads the cameras and the access to them: turns none on, asks the user
    /// nothing (F453).
    pub(super) fn read_cameras(&mut self, system: Arc<dyn CameraSystem>) {
        let following = Arc::clone(&self.following);
        self.reading = Some(self.spawn(|turn, inbox| async move {
            let changed = inbox.clone();
            let read = tokio::task::spawn_blocking(move || {
                if !following.swap(true, Ordering::Relaxed) {
                    system.follow(Box::new(move || {
                        let _ = changed.send(Wake::Launcher(LauncherWake::CamerasChanged));
                    }));
                }
                (system.cameras(), system.access())
            });
            if let Ok((cameras, access)) = read.await {
                let _ = inbox.send(Wake::Launcher(LauncherWake::Cameras(turn, cameras, access)));
            }
        }));
    }

    /// Prepares the images of `source` from now on, those of a camera in a
    /// mirror. The same ones go on undisturbed.
    fn show(
        &mut self,
        source: Option<(VideoId, LatestFrame, Facing)>,
        codecs: &Arc<dyn VideoCodecs>,
    ) {
        let same = match (&self.preview, &source) {
            (Some(shown), Some((video, frames, _))) => {
                shown.video == *video && shown.frames.same_channel(frames)
            }
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if same {
            return;
        }
        self.preview = None;
        let Some((video, frames, facing)) = source else {
            self.shown.send_replace(Vec::new());
            return;
        };
        let (pictures, latest) = watch::channel(None);
        let buffers = DisplayBuffers::new(Arc::clone(codecs));
        let followed = frames.clone();
        self.preview = Some(Preview {
            video,
            frames,
            _pump: self.spawn(|_, _| pump(followed, (buffers, facing), pictures)),
        });
        let shown = WatchedVideo {
            video,
            pictures: latest,
        };
        self.shown.send_replace(vec![shown]);
    }

    /// The answer, unless what asked for it was given up meanwhile.
    fn answer(&self, wake: LauncherWake) -> Option<LauncherEvent> {
        let current = |task: Option<&Task>, turn| task.is_some_and(|task| task.turn == turn);
        let refresh = self.refresh.as_ref().map(|(_, task)| task);
        match wake {
            LauncherWake::Listed(turn, sources) => {
                current(refresh, turn).then_some(LauncherEvent::Listed(sources))
            }
            LauncherWake::Pictured(turn, key, picture) => {
                current(refresh, turn).then_some(LauncherEvent::Pictured(key, picture))
            }
            LauncherWake::Cameras(turn, cameras, access) => {
                let reading = self.reading.as_ref();
                current(reading, turn).then_some(LauncherEvent::Cameras(cameras, access))
            }
            LauncherWake::SourceEnded => Some(LauncherEvent::SourceEnded),
            LauncherWake::CamerasChanged => None,
        }
    }
}

impl ShareDriver {
    /// Does what the launcher needs now, and nothing more. `me`: whose images
    /// the preview shows.
    pub(super) fn follow_launcher(&mut self, needs: LauncherNeeds, me: Option<UserId>) {
        let Some(backend) = &self.backend else {
            return;
        };
        let picker = Arc::clone(&backend.picker);
        self.launcher.refresh(picker, needs.sources);
        let images = self.webcam.images();
        let images = images.borrow();
        let source = needs.preview.zip(me).and_then(|(previewed, me)| {
            let (video, frames, facing) = match previewed {
                Previewed::Source => {
                    let prepared = self.prepared.as_ref()?;
                    (VideoId::share(me), prepared.preview(), Facing::AsSent)
                }
                Previewed::Camera => {
                    let frames = images.preview.clone()?;
                    (VideoId::webcam(me), frames, Facing::Mirrored)
                }
                Previewed::Webcam => {
                    let frames = images.sent.clone()?;
                    (VideoId::webcam(me), frames, Facing::Mirrored)
                }
            };
            Some((video, frames, facing))
        });
        self.launcher.show(source, &backend.codecs);
        self.follow_cameras(needs.cameras);
    }

    /// Reads the cameras as soon as they are shown, again after a right
    /// withdrawn then given back.
    fn follow_cameras(&mut self, shown: bool) {
        if !shown {
            self.launcher.reading = None;
        } else if self.launcher.reading.is_none()
            && let Some(cameras) = self.cameras()
        {
            self.launcher.read_cameras(cameras);
        }
    }

    /// Handles what comes for the launcher.
    pub(super) fn launcher_wake(&mut self, wake: LauncherWake) -> Option<LauncherEvent> {
        match wake {
            LauncherWake::SourceEnded => self.source_ended = None,
            LauncherWake::CamerasChanged => {
                // Nobody looks at the list any more otherwise.
                let shown = self.launcher.reading.is_some();
                if let Some(cameras) = self.cameras().filter(|_| shown) {
                    self.launcher.read_cameras(cameras);
                }
            }
            LauncherWake::Listed(..) | LauncherWake::Pictured(..) | LauncherWake::Cameras(..) => {}
        }
        self.launcher.answer(wake)
    }

    /// Cameras of the system.
    pub(super) fn cameras(&self) -> Option<Arc<dyn CameraSystem>> {
        self.backend.as_ref()?.cameras.clone()
    }
}

/// Lists the sources every 3 seconds, then draws those of this kind one after
/// the other: a window that does not answer delays the others by a second at
/// most, never the list (F452). Where the system has its own picker, once.
async fn refresh(
    picker: Arc<dyn SourcePicker>,
    kind: ShareSource,
    (turn, inbox): (u64, mpsc::UnboundedSender<Wake>),
) {
    let mut tick = tokio::time::interval(REFRESH);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let system = Arc::clone(&picker);
        let sources = tokio::task::spawn_blocking(move || system.sources()).await;
        let sources = sources.unwrap_or(Some(Vec::new()));
        let shown = |source: &&SourceOption| source.kind == kind;
        let keys: Option<Vec<_>> = sources.as_ref().map(|sources| {
            let shown = sources.iter().filter(shown);
            shown.map(|source| source.key).collect()
        });
        let _ = inbox.send(Wake::Launcher(LauncherWake::Listed(turn, sources)));
        let Some(keys) = keys else {
            return;
        };
        for key in keys {
            let system = Arc::clone(&picker);
            let picture = tokio::task::spawn_blocking(move || system.picture(key)).await;
            let picture = picture.unwrap_or(SourcePicture::Missing);
            let _ = inbox.send(Wake::Launcher(LauncherWake::Pictured(turn, key, picture)));
        }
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
                Err(error) => tracing::warn!("image of the preview not shown: {error}"),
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
