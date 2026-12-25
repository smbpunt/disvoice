//! Tests of my own images: the mirror for both kinds of picture (F480), the
//! source left as it is, several videos that do not disturb each other, and
//! the pace of each.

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

/// An image that carries its number.
fn numbered(number: u8) -> Option<Arc<VideoFrame>> {
    let size = FrameSize::new(4, 2).unwrap();
    let frame = VideoFrame::new(size, ColorRange::Full, Duration::ZERO, vec![number; 12]);
    Some(Arc::new(frame.unwrap()))
}

/// The images of `video` that get shown, with their instants in ms, for a
/// source that gives `count` of them, one every `every`, then stops moving.
async fn shown(video: VideoId, facing: Facing, count: u8, every: Duration) -> Vec<(u128, u8)> {
    let (source, frames) = watch::channel(None);
    let mut images = OwnImages::default();
    images.show([(video, frames, facing)], &system(false));
    let mut pictures = images.videos().borrow()[0].pictures.clone();
    let start = tokio::time::Instant::now();
    let watch = tokio::spawn(async move {
        let mut shown = Vec::new();
        while pictures.changed().await.is_ok() {
            let picture = pictures.borrow_and_update().clone().expect("some");
            let number = drawn(&picture, false).data()[0];
            shown.push((start.elapsed().as_millis(), number));
        }
        shown
    });
    for number in 0..count {
        source.send_replace(numbered(number));
        tokio::time::sleep(every).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    drop(images);
    watch.await.unwrap()
}

/// V7: 15 images of my share per second at most, the first one at once and the
/// one where it stops moving in the end.
#[tokio::test(start_paused = true)]
async fn my_share_is_shown_at_15_images_per_second_at_most() {
    let (_, share) = mine();
    for rate in [60, 30, 24] {
        let count = u8::try_from(2 * rate).unwrap();
        let every = Duration::from_secs(1) / rate;
        let shown = shown(share, Facing::AsSent, count, every).await;
        assert_eq!(shown[0], (0, 0), "{rate}: the first one at once");
        assert_eq!(shown.last().unwrap().1, count - 1, "{rate}: the last one");
        let apart = shown.windows(2).map(|pair| pair[1].0 - pair[0].0);
        assert!(apart.clone().all(|ms| ms >= 66), "{rate}: {shown:?}");
        // Nor much less often than that, whatever falls between two images.
        let average = apart.sum::<u128>() / (shown.len() as u128 - 1);
        assert!(average <= 70, "{rate}: {average} ms apart");
    }
}

/// V7: a share slower than that is shown as it comes, image by image.
#[tokio::test(start_paused = true)]
async fn a_slow_share_is_not_slowed_down() {
    let (_, share) = mine();
    for every in [70, 100, 700] {
        let shown = shown(share, Facing::AsSent, 10, Duration::from_millis(every)).await;
        let expected: Vec<_> = (0..10)
            .map(|number| (u128::from(every) * u128::from(number), number))
            .collect();
        assert_eq!(shown, expected);
    }
}

/// V7: my webcam keeps its own pace.
#[tokio::test(start_paused = true)]
async fn my_camera_keeps_its_pace() {
    let (webcam, _) = mine();
    let shown = shown(webcam, Facing::Mirrored, 60, Duration::from_millis(33)).await;
    let numbers: Vec<_> = shown.iter().map(|(_, number)| *number).collect();
    assert_eq!(numbers, (0..60).collect::<Vec<_>>());
    assert!(
        shown
            .iter()
            .all(|(at, number)| *at == 33 * u128::from(*number))
    );
}
