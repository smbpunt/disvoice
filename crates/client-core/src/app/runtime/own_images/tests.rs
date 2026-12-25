//! Tests of my own images: the mirror for both kinds of picture (F480), the
//! source left as it is, and several videos that do not disturb each other.

use std::any::Any;
use std::time::Duration;

use disvoice_protocol::UserId;

use super::*;
use crate::media::{ColorRange, DisplayBuffer, FrameSize, VideoDecoder, VideoEncoder};

/// System that draws from its own buffers, or not.
struct System {
    buffers: bool,
}

struct Buffer {
    size: FrameSize,
    holds: Option<VideoFrame>,
}

impl DisplayBuffer for Buffer {
    fn size(&self) -> FrameSize {
        self.size
    }

    fn fill(&mut self, frame: &VideoFrame) -> Result<(), MediaError> {
        self.holds = Some(frame.clone());
        Ok(())
    }
}

impl VideoCodecs for System {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        Err(MediaError::Stopped)
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        Err(MediaError::Stopped)
    }

    fn display_buffer(
        &self,
        size: FrameSize,
    ) -> Result<Option<Arc<dyn DisplayBuffer>>, MediaError> {
        let buffer = || Arc::new(Buffer { size, holds: None }) as _;
        Ok(self.buffers.then(buffer))
    }
}

fn system(buffers: bool) -> Arc<dyn VideoCodecs> {
    Arc::new(System { buffers })
}

/// Two lines of four pixels, and two pairs of colours.
const STRAIGHT: [u8; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 20, 21];
const FLIPPED: [u8; 12] = [4, 3, 2, 1, 8, 7, 6, 5, 20, 21, 10, 11];

fn frame(range: ColorRange) -> VideoFrame {
    let size = FrameSize::new(4, 2).unwrap();
    VideoFrame::new(size, range, Duration::ZERO, STRAIGHT.to_vec()).unwrap()
}

/// What the screen gets, whichever kind of picture it is.
fn drawn(picture: &Picture, buffers: bool) -> VideoFrame {
    match picture {
        Picture::Frame(frame) => {
            assert!(!buffers, "a buffer expected");
            VideoFrame::clone(frame)
        }
        Picture::Ready(buffer) => {
            assert!(buffers, "a frame expected");
            let any: &dyn Any = &**buffer;
            let buffer = any.downcast_ref::<Buffer>().expect("buffer of the test");
            buffer.holds.clone().expect("filled")
        }
    }
}

async fn first(videos: &WatchedVideos, video: VideoId) -> Picture {
    let found = videos
        .borrow()
        .iter()
        .find(|one| one.video == video)
        .cloned();
    let mut pictures = found.expect("shown").pictures;
    let picture = pictures.wait_for(Option::is_some).await;
    picture.expect("prepared").clone().expect("some")
}

fn mine() -> (VideoId, VideoId) {
    let me = UserId::new(1).unwrap();
    (VideoId::webcam(me), VideoId::share(me))
}

/// F480: my camera is flipped, whether the system draws from memory or from
/// its own buffers, and in both ranges of colours; my share is not; the images
/// that are sent are not touched.
#[tokio::test]
async fn my_camera_is_mirrored_in_both_kinds_of_picture() {
    let (webcam, share) = mine();
    for buffers in [false, true] {
        for range in [ColorRange::Limited, ColorRange::Full] {
            let taken = Arc::new(frame(range));
            let (_sender, frames) = watch::channel(Some(Arc::clone(&taken)));
            let mut images = OwnImages::default();
            let sources = [
                (webcam, frames.clone(), Facing::Mirrored),
                (share, frames, Facing::AsSent),
            ];
            images.show(sources, &system(buffers));
            let videos = images.videos();
            let seen = drawn(&first(&videos, webcam).await, buffers);
            assert_eq!((seen.data(), seen.range()), (&FLIPPED[..], range));
            let seen = drawn(&first(&videos, share).await, buffers);
            assert_eq!(seen.data(), STRAIGHT);
            assert_eq!(taken.data(), STRAIGHT, "sent as it was taken");
        }
    }
}

/// F459, F480: one that comes or goes leaves the other as it is, its last
/// picture on screen; another camera takes the place of the first one.
#[tokio::test]
async fn one_that_goes_leaves_the_other_alone() {
    let (webcam, share) = mine();
    let codecs = system(false);
    let taken = Some(Arc::new(frame(ColorRange::Full)));
    let (_camera, camera) = watch::channel(taken.clone());
    let (_screen, screen) = watch::channel(taken.clone());
    let filmed = || (webcam, camera.clone(), Facing::Mirrored);
    let shared = || (share, screen.clone(), Facing::AsSent);
    let mut images = OwnImages::default();
    let videos = images.videos();
    images.show([filmed(), shared()], &codecs);
    first(&videos, webcam).await;
    let kept = |at: usize| videos.borrow()[at].pictures.clone();
    let before = kept(0);
    first(&videos, share).await;

    images.show([filmed()], &codecs);
    assert_eq!(videos.borrow().len(), 1);
    assert!(kept(0).same_channel(&before) && before.borrow().is_some());
    images.show([shared(), filmed()], &codecs);
    assert!(kept(1).same_channel(&before));
    let (_other, other) = watch::channel(taken);
    images.show([(webcam, other, Facing::Mirrored)], &codecs);
    assert!(!kept(0).same_channel(&before));
    images.show([], &codecs);
    assert!(videos.borrow().is_empty());
}
