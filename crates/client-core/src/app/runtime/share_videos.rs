//! Images of the watched videos, published for the interface (F461): the list
//! of the videos, each with its latest picture, apart from the screens so that
//! only the video redraws at each picture. Opens their decoders, outside the
//! engine: one can take a second.

use std::sync::Arc;

use disvoice_protocol::{VideoSlot, VideoView, ViewMark};
use tokio::sync::{mpsc, watch};

use super::share::{ShareDriver, Wake, release};
use crate::app::model::ShareEvent;
use crate::i18n::{ErrorText, Translated};
use crate::media::{LatestPicture, MediaError, Picture, VideoCodecs, VideoId, ViewDecoder};
use crate::voice::{IncomingFrame, VoiceError};

/// A watched video and its latest picture. A new one is published each time
/// a video starts being watched, even the same one again.
#[derive(Debug, Clone)]
pub struct WatchedVideo {
    /// Whose video, share or webcam.
    pub video: VideoId,
    /// Its latest picture, kept while the video is paused (F465) or changes
    /// version (F468).
    pub pictures: LatestPicture,
}

/// All the watched videos; changes only when one is added or taken away.
pub type WatchedVideos = watch::Receiver<Vec<WatchedVideo>>;

/// Pictures of one video, for the place that draws it: they go on under a new
/// session, or if the video is watched again.
#[derive(Debug, Clone)]
pub struct VideoFeed {
    videos: WatchedVideos,
    video: VideoId,
    pictures: Option<LatestPicture>,
}

impl VideoFeed {
    /// Follows `video` among those watched, there already or not.
    pub fn new(videos: WatchedVideos, video: VideoId) -> Self {
        Self {
            videos,
            video,
            pictures: None,
        }
    }

    /// Waits for what is to be drawn next: the last picture, first the one
    /// there already is, or `Some(None)` while there is none any more. `None`
    /// once the engine has stopped. Nothing is lost if the wait is given up.
    pub async fn next(&mut self) -> Option<Option<Picture>> {
        loop {
            if self.lost() {
                return Some(None);
            }
            tokio::select! {
                changed = self.videos.changed() => changed.ok()?,
                Ok(()) = changed(self.pictures.as_mut()) => {
                    let pictures = self.pictures.as_mut()?;
                    return Some(pictures.borrow_and_update().clone());
                }
            }
        }
    }

    /// Takes the pictures of the video as it is watched now; `true` if it has
    /// just gone.
    fn lost(&mut self) -> bool {
        let video = self.video;
        let found = {
            let videos = self.videos.borrow_and_update();
            let mut videos = videos.iter();
            videos
                .find(|watched| watched.video == video)
                .map(|watched| watched.pictures.clone())
        };
        let Some(mut found) = found else {
            return self.pictures.take().is_some();
        };
        let held = self.pictures.as_ref();
        if !held.is_some_and(|held| held.same_channel(&found)) {
            // The one there already is counts as new.
            found.mark_changed();
            self.pictures = Some(found);
        }
        false
    }
}

/// Waits for the next picture; for ever without a video.
async fn changed(pictures: Option<&mut LatestPicture>) -> Result<(), watch::error::RecvError> {
    match pictures {
        Some(pictures) => pictures.changed().await,
        None => std::future::pending().await,
    }
}

/// "Engine" end of the published images.
pub(super) struct VideoPublisher {
    videos: watch::Sender<Vec<WatchedVideo>>,
    /// What is published, to change only what changed.
    shown: Vec<(VideoSlot, ViewMark)>,
}

impl VideoPublisher {
    /// Nothing published yet.
    pub(super) fn new() -> (Self, WatchedVideos) {
        let (videos, feed) = watch::channel(Vec::new());
        let shown = Vec::new();
        (Self { videos, shown }, feed)
    }

    /// Videos watched now, in the order of their slots.
    pub(super) fn show(&mut self, videos: Vec<(VideoView, LatestPicture)>) {
        let keys: Vec<_> = videos.iter().map(|(view, _)| key(view)).collect();
        if keys == self.shown {
            return;
        }
        self.shown = keys;
        let videos = videos.into_iter().map(|(view, pictures)| WatchedVideo {
            video: VideoId::of(&view),
            pictures,
        });
        self.videos.send_replace(videos.collect());
    }
}

fn key(view: &VideoView) -> (VideoSlot, ViewMark) {
    (view.slot, view.mark)
}

impl ShareDriver {
    /// Opens the decoder of a view outside the engine, which stays free
    /// meanwhile; it comes back as a wake-up.
    pub(super) fn open_decoder(&self, codecs: Arc<dyn VideoCodecs>, view: VideoView) {
        let inbox = self.inbox.clone();
        tokio::spawn(async move {
            let opened = tokio::task::spawn_blocking(move || ViewDecoder::open(codecs)).await;
            let opened = opened.unwrap_or(Err(MediaError::Stopped));
            let _ = inbox.send(Wake::DecoderOpened(view, opened));
        });
    }

    /// The decoder of a view is open, or could not be: nothing to say if the
    /// view is gone in the meantime.
    pub(super) async fn decoder_opened(
        &mut self,
        view: &VideoView,
        opened: Result<ViewDecoder, MediaError>,
        audio: mpsc::Sender<IncomingFrame>,
    ) -> Option<ShareEvent> {
        let Some(screen) = self.screen.as_mut() else {
            // Freeing a decoder of the system can take time.
            release(opened);
            return None;
        };
        let share = &mut screen.share;
        let plugged = match opened {
            Ok(decoder) => share.decode(view, decoder, audio).await,
            Err(error) => Err(error),
        };
        let error = match plugged {
            Ok(()) => return None,
            // The end of the session comes next, as a wake-up of its own: the
            // view is then asked for again.
            Err(MediaError::Transport(VoiceError::Closed)) => return None,
            Err(error) => error,
        };
        let videos = share.videos();
        let watched = videos.iter().any(|(held, _)| key(held) == key(view));
        let error = Translated::new(|lang| ErrorText::Media(&error).text(lang));
        watched.then(|| ShareEvent::ViewFailed(VideoId::of(view), error))
    }
}
