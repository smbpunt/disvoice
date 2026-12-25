//! Watched videos of a `screen` session (F461): the whole list of views each
//! time ([`ScreenShare::receive`]), one decoder per video, opened by the
//! caller outside its loop and plugged in once ready
//! ([`ScreenShare::decode`]).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::thread::JoinHandle;

use disvoice_protocol::{ClientMessage, VideoSlot, VideoView, VideoViews};
use tokio::sync::mpsc;

use super::{ScreenShare, offer};
use crate::media::MediaError;
use crate::media::display::{LatestPicture, ViewDecoder};
use crate::media::viewer::{self, Showcase};
use crate::media::views::VideoId;
use crate::voice::IncomingFrame;
use crate::voice::screen_transport::{TrackGroup, ViewerRoutes};

/// A watched video.
pub(super) struct Watched {
    view: VideoView,
    pictures: LatestPicture,
    showcase: Arc<Showcase>,
    decoding: Decoding,
}

enum Decoding {
    /// The decoder is being opened.
    Opening,
    Started(JoinHandle<()>),
}

/// Watched videos, by slot.
pub(super) type WatchedVideos = BTreeMap<VideoSlot, Watched>;

/// Same video under the same mark? Its version and its sound may change.
fn same(one: &VideoView, other: &VideoView) -> bool {
    (one.slot, one.mark, VideoId::of(one)) == (other.slot, other.mark, VideoId::of(other))
}

impl ScreenShare {
    /// Receives these views and no other, as asked of the server by
    /// `set_video_views`; to call as soon as that list is known, without
    /// waiting for its `ack`. A video that stays goes on, last picture
    /// included, whatever changes of its version or its sound; one that goes
    /// away frees its decoder. What still arrives of a previous view is
    /// recognised by its mark, and thrown away.
    ///
    /// Returns the videos that were not watched before: a decoder is to be
    /// opened for each ([`ViewDecoder::open`]), then given to
    /// [`Self::decode`].
    pub async fn receive(&mut self, views: &VideoViews) -> Result<Vec<VideoView>, MediaError> {
        let listed = views.as_slice();
        for thread in self.retain(|held| listed.iter().any(|view| same(view, held))) {
            // It stops once the session has dropped its queue.
            drop(tokio::task::spawn_blocking(move || join(thread)));
        }
        let mut added = Vec::new();
        for view in listed {
            match self.watched.get_mut(&view.slot) {
                Some(watched) => watched.view = *view,
                None => {
                    let (showcase, pictures) = Showcase::new();
                    let watched = Watched {
                        view: *view,
                        pictures,
                        showcase,
                        decoding: Decoding::Opening,
                    };
                    self.watched.insert(view.slot, watched);
                    added.push(*view);
                }
            }
        }
        self.session.receive(views.clone()).await?;
        Ok(added)
    }

    /// Offer of the tracks that the watched videos still need, if any. To
    /// send after `set_video_views`: the server refuses the one of someone
    /// who neither shares nor watches anything.
    pub async fn offer_views(&mut self) -> Result<Option<ClientMessage>, MediaError> {
        let slots = self.watched.keys().copied().map(TrackGroup::Received);
        offer(&self.session, slots.collect()).await
    }

    /// The decoder of a view is open: its pictures are decoded from the next
    /// key frame, and its sound goes to the audio engine (`audio`:
    /// [`crate::VoiceLink::share`]). Without effect if the view is gone in the
    /// meantime.
    pub async fn decode(
        &mut self,
        view: &VideoView,
        decoder: ViewDecoder,
        audio: mpsc::Sender<IncomingFrame>,
    ) -> Result<(), MediaError> {
        let held = self.watched.get_mut(&view.slot);
        let awaiting = held.filter(|held| same(&held.view, view));
        let Some(watched) = awaiting else {
            return Self::unused(decoder);
        };
        if let Decoding::Started(_) = watched.decoding {
            return Self::unused(decoder);
        }
        let key = (view.slot, view.mark);
        let outlet = self.session.decoder_outlet(key);
        let showcase = Arc::clone(&watched.showcase);
        let (thread, video) = viewer::start(decoder, showcase, outlet)?;
        watched.decoding = Decoding::Started(thread);
        let routes = ViewerRoutes { video, audio };
        Ok(self.session.plug_decoder(key, routes).await?)
    }

    /// No view awaits this decoder: freeing one of the system can take time.
    fn unused(decoder: ViewDecoder) -> Result<(), MediaError> {
        drop(tokio::task::spawn_blocking(move || drop(decoder)));
        Ok(())
    }

    /// Watches nothing any more, and waits for the decoders to be freed. The
    /// empty `set_video_views` is still to be sent by the caller if it is the
    /// origin.
    pub async fn unwatch(&mut self) {
        let threads = self.retain(|_| false);
        // On failure, the session is gone, and the queues with it.
        let _ = self.session.receive(VideoViews::default()).await;
        let joined = tokio::task::spawn_blocking(move || threads.into_iter().for_each(join));
        if joined.await.is_err() {
            tracing::warn!("decoding threads stop interrupted");
        }
    }

    /// These watched videos, and no other, are drawn nowhere: they are still
    /// decoded, but their pictures are not prepared for the screen. A video
    /// that comes back has its last one at once.
    pub fn hide(&mut self, hidden: &[VideoId]) {
        for watched in self.watched.values() {
            if hidden.contains(&VideoId::of(&watched.view)) {
                watched.showcase.hide();
            } else {
                watched.showcase.show();
            }
        }
    }

    /// Watched videos, and the last picture of each.
    pub fn videos(&self) -> Vec<(VideoView, LatestPicture)> {
        let watched = self.watched.values();
        watched
            .map(|held| (held.view, held.pictures.clone()))
            .collect()
    }

    /// This video has stopped on the server: its decoder is freed without
    /// waiting for the next list.
    pub(super) async fn video_ended(&mut self, video: VideoId) -> Result<(), MediaError> {
        let views = self.watched.values().map(|held| held.view);
        let left = views.filter(|view| VideoId::of(view) != video).collect();
        let left = VideoViews::new(left).unwrap_or_default();
        self.receive(&left).await.map(drop)
    }

    /// Keeps these views only; returns the threads of the others.
    fn retain(&mut self, keep: impl Fn(&VideoView) -> bool) -> Vec<JoinHandle<()>> {
        let gone = self.watched.extract_if(.., |_, held| !keep(&held.view));
        gone.filter_map(|(_, held)| match held.decoding {
            Decoding::Opening => None,
            Decoding::Started(thread) => Some(thread),
        })
        .collect()
    }
}

/// Waits for the end of a decoding thread.
fn join(thread: JoinHandle<()>) {
    if thread.join().is_err() {
        tracing::warn!("a decoding thread panicked");
    }
}
