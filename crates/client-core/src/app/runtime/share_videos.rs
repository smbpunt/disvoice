//! Images of the watched videos, published for the interface (F461): the list
//! of the videos, each with its latest picture, apart from the screens so that
//! only the video redraws at each picture. Opens their decoders, outside the
//! engine: one can take a second.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use disvoice_protocol::{VideoKind, VideoSlot, VideoView, ViewMark};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::share::{ShareDriver, Wake, release};
use crate::app::model::ShareEvent;
use crate::i18n::{ErrorText, Translated};
use crate::media::{LatestPicture, MediaError, Picture, VideoCodecs, VideoId, ViewDecoder};
use crate::voice::{IncomingFrame, VoiceError};

/// Image of the first watched share, the latest only; `None` when nothing
/// is watched.
pub type VideoFeed = watch::Receiver<Option<Picture>>;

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

/// What the interface reads.
#[derive(Clone)]
pub(super) struct VideoFeeds {
    pub(super) first: VideoFeed,
    pub(super) all: WatchedVideos,
}

/// "Engine" end of the published images.
pub(super) struct VideoPublisher {
    first: watch::Sender<Option<Picture>>,
    all: watch::Sender<Vec<WatchedVideo>>,
    /// What is published, to change only what changed.
    shown: Vec<(VideoSlot, ViewMark)>,
    forward: Option<(VideoSlot, ViewMark, JoinHandle<()>)>,
    /// Number of the task that publishes in `first`: aborted, one may still be
    /// running, and must not publish after the next.
    turn: Arc<AtomicU64>,
}

impl VideoPublisher {
    /// Nothing published yet.
    pub(super) fn new() -> (Self, VideoFeeds) {
        let (first, single) = watch::channel(None);
        let (all, videos) = watch::channel(Vec::new());
        let publisher = Self {
            first,
            all,
            shown: Vec::new(),
            forward: None,
            turn: Arc::default(),
        };
        let feeds = VideoFeeds {
            first: single,
            all: videos,
        };
        (publisher, feeds)
    }

    /// Videos watched now, in the order of their slots.
    pub(super) fn show(&mut self, videos: Vec<(VideoView, LatestPicture)>) {
        let keys: Vec<_> = videos.iter().map(|(view, _)| key(view)).collect();
        if keys == self.shown {
            return;
        }
        self.shown = keys;
        let mut shares = videos.iter();
        let share = shares.find(|(view, _)| view.kind == VideoKind::Share);
        self.follow_first(share);
        let videos = videos.into_iter().map(|(view, pictures)| WatchedVideo {
            video: VideoId::of(&view),
            pictures,
        });
        self.all.send_replace(videos.collect());
    }

    /// Publishes the pictures of the first share, unless it already does.
    fn follow_first(&mut self, share: Option<&(VideoView, LatestPicture)>) {
        let followed = self.forward.as_ref().map(|(slot, mark, _)| (*slot, *mark));
        if followed == share.map(|(view, _)| key(view)) {
            return;
        }
        self.stop();
        let Some((view, pictures)) = share else {
            return;
        };
        let (first, mut pictures) = (self.first.clone(), pictures.clone());
        let turn = Arc::clone(&self.turn);
        let mine = turn.load(Ordering::Acquire);
        let task = tokio::spawn(async move {
            while pictures.changed().await.is_ok() {
                let picture = pictures.borrow_and_update().clone();
                // Under the lock of the feed, which `stop` takes after having
                // changed the turn.
                first.send_if_modified(|shown| {
                    let current = turn.load(Ordering::Acquire) == mine;
                    if current {
                        *shown = picture;
                    }
                    current
                });
            }
        });
        self.forward = Some((view.slot, view.mark, task));
    }

    fn stop(&mut self) {
        self.turn.fetch_add(1, Ordering::AcqRel);
        if let Some((.., task)) = self.forward.take() {
            task.abort();
        }
        self.first.send_replace(None);
    }
}

impl Drop for VideoPublisher {
    fn drop(&mut self) {
        self.stop();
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
