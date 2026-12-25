//! Tests of the display buffers: used in turn, never while someone holds one,
//! all freed with their video.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::*;
use crate::media::{ColorRange, VideoEncoder};

/// System whose buffers are counted.
#[derive(Default)]
struct Counted {
    created: AtomicUsize,
    alive: Arc<AtomicUsize>,
    /// The next buffer is refused.
    broken: Mutex<bool>,
}

struct Buffer {
    number: usize,
    size: FrameSize,
    /// First byte of the picture it holds.
    holds: u8,
    alive: Arc<AtomicUsize>,
}

impl DisplayBuffer for Buffer {
    fn size(&self) -> FrameSize {
        self.size
    }

    fn fill(&mut self, frame: &VideoFrame) -> Result<(), MediaError> {
        self.holds = frame.data()[0];
        Ok(())
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.alive.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The frame is made of the byte received.
struct Echo;

impl VideoDecoder for Echo {
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError> {
        Ok(Some(frame(data[0], size(4))))
    }
}

impl VideoCodecs for Counted {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        Err(MediaError::Stopped)
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        Ok(Box::new(Echo))
    }

    fn display_buffer(
        &self,
        size: FrameSize,
    ) -> Result<Option<Arc<dyn DisplayBuffer>>, MediaError> {
        if *self.broken.lock().unwrap() {
            return Err(MediaError::Codec("no buffer".into()));
        }
        self.alive.fetch_add(1, Ordering::Relaxed);
        Ok(Some(Arc::new(Buffer {
            number: self.created.fetch_add(1, Ordering::Relaxed),
            size,
            holds: 0,
            alive: Arc::clone(&self.alive),
        })))
    }
}

fn size(width: u32) -> FrameSize {
    FrameSize::new(width, 2).unwrap()
}

fn frame(value: u8, size: FrameSize) -> VideoFrame {
    let data = vec![value; size.nv12_len()];
    VideoFrame::new(size, ColorRange::Full, Duration::ZERO, data).unwrap()
}

/// Number and content of the buffer of a picture.
fn read(picture: &Picture) -> (usize, u8) {
    let Picture::Ready(buffer) = picture else {
        panic!("a buffer expected: {picture:?}");
    };
    let any: &dyn Any = &**buffer;
    let buffer = any.downcast_ref::<Buffer>().expect("buffer of the test");
    (buffer.number, buffer.holds)
}

/// T165: four buffers, used in turn, whatever the number of pictures; another
/// size replaces them; the end of the video frees them, except what is still
/// on screen.
#[test]
fn four_buffers_are_used_in_turn_and_freed() {
    let system = Arc::new(Counted::default());
    let alive = || system.alive.load(Ordering::Relaxed);
    let mut decoder = ViewDecoder::open(Arc::clone(&system) as _).unwrap();
    let mut on_screen = None;
    for value in 0..40 {
        let decoded = decoder.decode(&[value]).unwrap().unwrap();
        let picture = decoder.prepare(decoded).unwrap();
        assert_eq!(read(&picture), (value as usize % 4, value));
        on_screen = Some(picture);
    }
    assert_eq!((system.created.load(Ordering::Relaxed), alive()), (4, 4));
    // Another version (F468): the previous picture stays whole.
    for value in 0..8 {
        let picture = decoder.prepare(frame(value, size(8))).unwrap();
        assert_eq!(picture.size(), size(8));
    }
    assert_eq!(alive(), 5);
    let shown = on_screen.take().expect("on screen");
    assert_eq!((shown.size(), read(&shown)), (size(4), (3, 39)));
    drop(shown);
    assert_eq!(alive(), 4);
    drop(decoder);
    assert_eq!(alive(), 0);
}

/// A picture still held is never written over: another buffer takes its turn,
/// a new one if they are all held.
#[test]
fn a_buffer_that_someone_holds_is_not_filled_again() {
    let system = Arc::new(Counted::default());
    let mut decoder = ViewDecoder::open(Arc::clone(&system) as _).unwrap();
    let frozen = decoder.prepare(frame(100, size(4))).unwrap();
    for value in 0..12 {
        decoder.prepare(frame(value, size(4))).unwrap();
        assert_eq!(read(&frozen), (0, 100));
    }
    assert_eq!(system.created.load(Ordering::Relaxed), 4);
    let all: Vec<_> = (0..6)
        .map(|value| decoder.prepare(frame(value, size(4))).unwrap())
        .collect();
    let values: Vec<_> = all.iter().map(|picture| read(picture).1).collect();
    assert_eq!(values, [0, 1, 2, 3, 4, 5]);
    assert_eq!(read(&frozen), (0, 100));
}

/// A buffer refused by the system is an error, not a picture lost for good:
/// the next one is tried again.
#[test]
fn a_refused_buffer_is_tried_again() {
    let system = Arc::new(Counted::default());
    let mut decoder = ViewDecoder::open(Arc::clone(&system) as _).unwrap();
    *system.broken.lock().unwrap() = true;
    assert!(decoder.prepare(frame(1, size(4))).is_err());
    *system.broken.lock().unwrap() = false;
    assert_eq!(read(&decoder.prepare(frame(2, size(4))).unwrap()).1, 2);
}
