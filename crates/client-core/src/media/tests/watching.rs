//! What a participant watches: lists of views, decoders, images read back.

use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_protocol::{
    ClientMessage, ServerMessage, UserId, VideoEvent, VideoKind, ViewAudio, ViewVersion,
};
use tokio::sync::mpsc;

use super::codecs::TestCodecs;
use super::{Peer, WAIT};
use crate::media::fake::{pattern, psnr, read_pattern};
use crate::media::views::WantedVideo;
use crate::media::{FrameSize, LatestPicture, VideoFrame, VideoId, ViewDecoder};
use crate::voice::IncomingFrame;

/// Decoder of a view, opened as the application does: outside its loop.
pub(super) async fn decoder(codecs: &Arc<TestCodecs>) -> ViewDecoder {
    let codecs = Arc::clone(codecs);
    let open = move || ViewDecoder::open(codecs);
    let opened = tokio::task::spawn_blocking(open).await.unwrap();
    opened.unwrap()
}

impl Peer {
    /// Watches `sharer`; returns the received share sound.
    pub(super) async fn watch(&mut self, sharer: &mut Peer) -> mpsc::Receiver<IncomingFrame> {
        let (offer, received) = self.start_watch(sharer).await;
        self.negotiate(offer).await;
        received
    }

    /// Watches `sharer`, who is told which versions to send; returns the
    /// offer, not yet sent, and the received share sound.
    pub(super) async fn start_watch(
        &mut self,
        sharer: &mut Peer,
    ) -> (Option<ClientMessage>, mpsc::Receiver<IncomingFrame>) {
        let (audio, received) = mpsc::channel(1_000);
        let offer = self.ask_view(Some(sharer.id()), &audio).await;
        sharer.follow_wanted().await;
        (offer, received)
    }

    /// Watches the share of `sharer` alone, or nothing; returns the offer, not
    /// yet sent.
    pub(super) async fn ask_view(
        &mut self,
        sharer: Option<UserId>,
        audio: &mpsc::Sender<IncomingFrame>,
    ) -> Option<ClientMessage> {
        self.views.watch(sharer);
        self.follow_views(audio).await
    }

    /// Watches nothing any more.
    pub(super) async fn watch_nothing(&mut self) {
        let (audio, _) = mpsc::channel(1);
        self.ask_view(None, &audio).await;
    }

    /// Watches these videos and no other, whose sharers already know what to
    /// send; negotiates the tracks that are missing.
    pub(super) async fn show(
        &mut self,
        videos: &[WantedVideo],
        audio: &mpsc::Sender<IncomingFrame>,
    ) {
        self.views.show(videos);
        let offer = self.follow_views(audio).await;
        self.negotiate(offer).await;
    }

    /// The session follows the wanted list, the server accepts it, and each
    /// video added gets its decoder.
    async fn follow_views(&mut self, audio: &mpsc::Sender<IncomingFrame>) -> Option<ClientMessage> {
        let added = self.share.receive(self.views.wanted()).await.unwrap();
        let (number, message) = self.views.next().expect("list to send");
        self.request(message).await;
        assert!(self.views.accepted(number));
        let offer = self.share.offer_views().await.unwrap();
        for view in &added {
            let decoder = decoder(&self.decoders).await;
            let decode = self.share.decode(view, decoder, audio.clone());
            decode.await.unwrap();
        }
        offer
    }

    /// Waits for the next `video_versions_wanted`: [`Self::expect`] passes it
    /// to the chain.
    pub(super) async fn follow_wanted(&mut self) {
        self.expect(|message| {
            matches!(
                message,
                ServerMessage::Video(VideoEvent::VideoVersionsWanted { .. })
            )
        })
        .await;
    }

    /// Images of the first watched video.
    pub(super) fn pictures(&self) -> LatestPicture {
        let videos = self.share.videos();
        videos.into_iter().next().expect("watched share").1
    }

    /// Images of this video.
    pub(super) fn pictures_of(&self, video: VideoId) -> LatestPicture {
        let mut videos = self.share.videos().into_iter();
        let found = videos.find(|(view, _)| VideoId::of(view) == video);
        found.unwrap_or_else(|| panic!("not watched: {video:?}")).1
    }
}

/// Share or webcam of someone, received in full; the sound is that of a share.
pub(super) fn full(user: UserId, kind: VideoKind) -> WantedVideo {
    WantedVideo {
        video: VideoId { user, kind },
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    }
}

/// Last image, if there is one.
pub(super) fn last(pictures: &mut LatestPicture) -> Option<Arc<VideoFrame>> {
    let picture = pictures.borrow_and_update();
    picture.as_ref().map(|picture| Arc::clone(picture.frame()))
}

/// Decoded image read back: label, number, size and quality.
#[derive(Debug, Clone, Copy)]
pub(super) struct Seen {
    pub(super) tag: u8,
    pub(super) index: u32,
    pub(super) size: FrameSize,
    pub(super) psnr: f64,
}

/// Reads back a decoded image and compares it with the sent image.
pub(super) fn seen(frame: &VideoFrame) -> Seen {
    let (tag, index) = read_pattern(frame);
    let sent = pattern(frame.size(), tag, index);
    Seen {
        tag,
        index,
        size: frame.size(),
        psnr: psnr(&sent, frame),
    }
}

/// Images of the first video of `viewer` (each new published image), as long
/// as `more` asks for it; fails after [`WAIT`]. `more` is also rechecked
/// without a new image: it may be waiting for something else (lost packets).
pub(super) async fn frames_while(viewer: &Peer, more: impl FnMut(&[Seen]) -> bool) -> Vec<Seen> {
    pictures_while(viewer.pictures(), more).await
}

/// Same for the images of one video.
pub(super) async fn pictures_while(
    mut pictures: LatestPicture,
    mut more: impl FnMut(&[Seen]) -> bool,
) -> Vec<Seen> {
    let deadline = Instant::now() + WAIT;
    let mut seen_frames = Vec::new();
    while more(&seen_frames) {
        assert!(
            Instant::now() < deadline,
            "waited too long: {} images seen",
            seen_frames.len()
        );
        if let Ok(changed) =
            tokio::time::timeout(Duration::from_millis(100), pictures.changed()).await
        {
            changed.expect("decoding thread stopped");
            if let Some(frame) = last(&mut pictures) {
                seen_frames.push(seen(&frame));
            }
        }
    }
    seen_frames
}

/// Waits until `viewer` has mounted `count` images; returns them.
pub(super) async fn frames_until(viewer: &Peer, count: usize) -> Vec<Seen> {
    frames_while(viewer, |seen| seen.len() < count).await
}

/// Waits for the first image mounted by `viewer`, which must come from the
/// share labelled `tag`: an image from another share fails the
/// test.
pub(super) async fn first_frame_of(viewer: &Peer, tag: u8) -> Seen {
    first_picture_of(viewer.pictures(), tag).await
}

/// Same for the images of one video.
pub(super) async fn first_picture_of(pictures: LatestPicture, tag: u8) -> Seen {
    let first = pictures_while(pictures, |seen| seen.is_empty()).await[0];
    assert_eq!(first.tag, tag, "image from another share: {first:?}");
    first
}
