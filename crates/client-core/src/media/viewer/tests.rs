//! Tests of the decoding thread: what it prepares for the screen, and when.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use disvoice_protocol::{VideoSlot, ViewMark};

use super::*;
use crate::media::{ColorRange, DisplayBuffer, FrameSize, VideoCodecs, VideoDecoder, VideoEncoder};
use crate::voice::screen_transport::ScreenSession;

const WAIT: Duration = Duration::from_secs(5);

/// Codecs whose pictures are of one grey, that of their first byte, and which
/// count the pictures copied for the screen.
#[derive(Clone, Default)]
struct Copies(Arc<AtomicUsize>);

struct Grey;

impl VideoDecoder for Grey {
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
        Ok(Some(grey(data[0])))
    }
}

struct Counted(Copies);

impl DisplayBuffer for Counted {
    fn size(&self) -> FrameSize {
        size()
    }

    fn fill(&mut self, _: &VideoFrame) -> Result<(), MediaError> {
        self.0.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

impl VideoCodecs for Copies {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        Err(MediaError::Stopped)
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        Ok(Box::new(Grey))
    }

    fn display_buffer(&self, _: FrameSize) -> Result<Option<Arc<dyn DisplayBuffer>>, MediaError> {
        Ok(Some(Arc::new(Counted(self.clone()))))
    }
}

fn size() -> FrameSize {
    FrameSize::new(4, 2).unwrap()
}

fn grey(value: u8) -> VideoFrame {
    let data = vec![value; size().nv12_len()];
    VideoFrame::new(size(), ColorRange::Full, Duration::ZERO, data).unwrap()
}

/// Gives a picture to the thread, and waits until it is done with it.
fn decoded(queue: &SyncSender<ReceivedVideo>, value: u8) {
    let data: Arc<[u8]> = Arc::from([value]);
    let video = ReceivedVideo {
        data: Arc::clone(&data),
        timestamp: Duration::ZERO,
    };
    queue.send(video).unwrap();
    let deadline = Instant::now() + WAIT;
    while Arc::strong_count(&data) > 1 {
        assert!(Instant::now() < deadline, "picture never decoded");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// F465, F467: nothing is copied for the screen nor published while a video is
/// drawn nowhere; drawn again, its last picture is there at once, and the next
/// ones are prepared as before. The interface learns of its end.
#[tokio::test]
async fn a_hidden_video_is_decoded_without_being_copied() {
    let copies = Copies::default();
    let copied = || copies.0.load(Ordering::SeqCst);
    let session = ScreenSession::start(IpAddr::V4(Ipv4Addr::LOCALHOST));
    let session = session.await.unwrap();
    let outlet = session.decoder_outlet((VideoSlot::FIRST, ViewMark(1)));
    let (showcase, mut pictures) = Showcase::new();
    let decoder = ViewDecoder::open(Arc::new(copies.clone())).unwrap();
    let (thread, queue) = start(decoder, Arc::clone(&showcase), outlet).unwrap();
    decoded(&queue, 1);
    assert_eq!(copied(), 1);
    pictures.mark_unchanged();

    showcase.hide();
    decoded(&queue, 2);
    showcase.hide();
    decoded(&queue, 3);
    assert_eq!(copied(), 1, "copied for nobody");
    assert!(!pictures.has_changed().unwrap());
    assert!(pictures.borrow().is_some(), "the last picture stays");

    showcase.show();
    let shown = pictures.borrow_and_update().clone().expect("a picture");
    assert_eq!(shown.frame().data()[0], 3);
    // Said again, nothing comes back.
    showcase.show();
    assert!(!pictures.has_changed().unwrap());
    decoded(&queue, 4);
    assert_eq!(copied(), 2);
    assert!(pictures.has_changed().unwrap());

    drop((queue, showcase));
    thread.join().unwrap();
    assert!(pictures.has_changed().is_err());
}
