//! Borders of the share chain with the system (F129): capture of
//! the screen or a window, share sound, H.264 encoder and decoder (the cameras
//! have theirs, `media::camera`).
//! Defined here, on the consumer side; implemented by `crates/platform`
//! (ScreenCaptureKit and VideoToolbox on macOS, Windows.Graphics.Capture,
//! WASAPI and Media Foundation on Windows) and by the test fakes
//! (`media::fake`). No system-specific type crosses them: in-memory
//! images ([`VideoFrame`], [`EncodedFrame`]) and samples.
//!
//! Threads: a source pushes from the thread the system gives it
//! (capture callback), never waiting; the encoder and the
//! decoder are called from a dedicated `client-core` thread, never from
//! a Tokio task, and may therefore block for the duration of one image.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use disvoice_protocol::ShareSource;
use rtrb::{Producer, RingBuffer};
use tokio::sync::watch;

use super::MediaError;
use super::frame::{EncodedFrame, FrameKind, FrameSize, VideoFrame};
use super::pacing::EncoderTarget;
use super::sender::Feed;

/// Share sound buffered between the system callback and the Opus
/// encoder: 200 ms of stereo at 48 kHz.
const AUDIO_RING_SAMPLES: usize = 2 * 48_000 / 5;

/// What became of an image pushed into a [`FrameSink`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// The image is the last one now: shown, and encoded if someone receives
    /// it.
    Queued,
    /// Captured before "Share": thrown away, the next ones are awaited (F486).
    Early,
    /// The share is over, or goes on with another source: this one may stop.
    Closed,
}

/// Why a source stopped by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceEnd {
    /// The shared window closed, or its application (F555).
    Closed,
    /// Anything else: screen or camera unplugged, graphics device lost,
    /// capture stopped in the controls of the system.
    Interrupted,
}

/// Follows a source: `None` as long as it goes on. The first reason stays.
pub type SourceEnding = watch::Receiver<Option<SourceEnd>>;

/// Where a [`ScreenSource`] pushes its images. Never
/// waits for the encoders: only the last image is kept, and an encoder that is
/// late never sees the ones in between. Callable from a capture system
/// callback, which is not a real-time audio callback: it takes a brief lock,
/// and the image arrives already allocated.
#[derive(Debug, Clone)]
pub struct FrameSink {
    feed: Arc<Feed>,
}

impl FrameSink {
    /// Pushes a captured image.
    pub fn push(&self, frame: VideoFrame) -> Delivery {
        self.feed.push(frame)
    }

    /// The source stopped by itself: the chain then stops the
    /// share and announces it (F124), with a sound if its window closed
    /// (F555). Callable from any thread, without waiting; no effect after the
    /// share ends.
    pub fn end(&self, why: SourceEnd) {
        self.feed.end(why);
    }
}

/// Entry of a source, and where its images arrive: the preview first.
pub(crate) fn frame_feed() -> (FrameSink, Arc<Feed>) {
    let feed = Arc::new(Feed::new());
    let sink = FrameSink {
        feed: Arc::clone(&feed),
    };
    (sink, feed)
}

/// Where a [`ShareAudioSource`] writes the share sound: interleaved stereo
/// (left, right), 48 kHz, as `f32` from -1 to 1. The source converts its
/// own format (integers, separate channels) before writing. Without
/// allocation or lock: callable from a real-time callback.
pub struct ShareAudioSink {
    samples: Producer<f32>,
    closed: Arc<AtomicBool>,
}

impl ShareAudioSink {
    /// Writes interleaved stereo samples; returns the number of images
    /// (pairs) written. If the encoder no longer keeps up, the excess is lost.
    pub fn write(&mut self, interleaved: &[f32]) -> usize {
        let pairs = (interleaved.len() / 2).min(self.samples.slots() / 2);
        let Ok(chunk) = self.samples.write_chunk_uninit(pairs * 2) else {
            return 0;
        };
        chunk.fill_from_iter(interleaved.iter().copied());
        pairs
    }

    /// Is the share over? The source may then stop.
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }
}

impl std::fmt::Debug for ShareAudioSink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ShareAudioSink")
            .finish_non_exhaustive()
    }
}

/// "Encoder" end of a [`ShareAudioSink`].
pub(crate) struct AudioQueue {
    pub(crate) samples: rtrb::Consumer<f32>,
    closed: Arc<AtomicBool>,
}

impl AudioQueue {
    /// Throws away what is waiting.
    pub(crate) fn clear(&mut self) {
        if let Ok(chunk) = self.samples.read_chunk(self.samples.slots()) {
            chunk.commit_all();
        }
    }
}

impl Drop for AudioQueue {
    fn drop(&mut self) {
        // Read by the source, which stops ([`ShareAudioSink::is_closed`]).
        self.closed.store(true, Ordering::Relaxed);
    }
}

/// Buffer between a sound source and the Opus encoding thread.
pub(crate) fn audio_queue() -> (ShareAudioSink, AudioQueue) {
    let (producer, consumer) = RingBuffer::new(AUDIO_RING_SAMPLES);
    let closed = Arc::new(AtomicBool::new(false));
    let sink = ShareAudioSink {
        samples: producer,
        closed: Arc::clone(&closed),
    };
    let queue = AudioQueue {
        samples: consumer,
        closed,
    };
    (sink, queue)
}

/// What the chain asks of the capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureRequest {
    /// Maximum size of the images: the source keeps its proportions and does not
    /// enlarge them ([`FrameSize::fit_within`]). 1080p by default,
    /// 1440p in "Source" (F121).
    pub max_size: FrameSize,
    /// Frames per second targeted (30, or 60 in "Smooth").
    pub frame_rate: u32,
}

/// Capture of a screen or a window, chosen beforehand (system picker
/// or the interface's). The cursor is visible in the images (F121). Dropping
/// the source stops the capture.
pub trait ScreenSource: Send {
    /// Whole screen or window, announced by `start_share`.
    fn kind(&self) -> ShareSource;

    /// Starts the capture: the source pushes its NV12 images into `sink`,
    /// from its own thread, at most at the requested pace, until
    /// `sink` returns [`Delivery::Closed`] or it is dropped. The size
    /// of the images may change along the way (window resized). A
    /// source that stops by itself (window closed, screen unplugged)
    /// says so through [`FrameSink::end`].
    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError>;

    /// The same screen or window, for a second capture beside this one: the
    /// quality changes without choosing the source again, and this capture goes on until the
    /// other one replaces it (F456). Captures nothing before its
    /// own [`Self::start`].
    fn again(&self) -> Box<dyn ScreenSource>;
}

/// Share sound (F122): the system's without Disvoice's voice for
/// a screen, that of the window's application alone for a window. Dropping the
/// source stops the capture.
pub trait ShareAudioSource: Send {
    /// Starts the capture: the source writes into `sink` from its own
    /// thread. An error makes the share go out without sound.
    fn start(&mut self, sink: ShareAudioSink) -> Result<(), MediaError>;

    /// The same sound, to capture it again without choosing the source again:
    /// a sound left out can be put back while sharing (F456). Captures nothing
    /// before its own [`Self::start`].
    fn again(&self) -> Box<dyn ShareAudioSource>;
}

/// H.264 encoder without B-frames (Constrained Baseline profile `42e01f`).
pub trait VideoEncoder: Send {
    /// Encodes an image; `wanted` at [`FrameKind::Key`] forces a key frame
    /// (IDR, preceded by SPS and PPS), [`FrameKind::Delta`] lets the
    /// encoder choose. Returns the encoded image ready, or `None` if the encoder
    /// skipped it (bitrate regulation) or will return it later. An
    /// asynchronous implementation may return here an image from a previous
    /// call, at most one per call. An image of a size different from
    /// the previous one starts with a key frame.
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError>;

    /// Bitrate and pace targeted, applied from the next image.
    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError>;
}

/// H.264 decoder.
pub trait VideoDecoder: Send {
    /// Decodes a received image (Annex B, as returned by a
    /// [`VideoEncoder`]); returns the decoded image, or `None` if the decoder
    /// has nothing to show yet. An error makes a key frame be requested again.
    /// The timestamp of the returned image is replaced by the network's.
    fn decode(&mut self, data: &[u8]) -> Result<Option<VideoFrame>, MediaError>;
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::media::frame::ColorRange;

    /// F486: before "Share", only the preview has the images, the last one;
    /// the source never waits, however many it pushes.
    #[test]
    fn a_source_fills_its_preview_without_ever_waiting() {
        let (sink, feed) = frame_feed();
        let size = FrameSize::new(2, 2).unwrap();
        let frame = |ms| {
            let at = Duration::from_millis(ms);
            VideoFrame::new(size, ColorRange::Full, at, vec![0; 6]).unwrap()
        };
        let preview = feed.preview();
        assert!(preview.borrow().is_none());
        for ms in 0..100 {
            assert_eq!(sink.push(frame(ms)), Delivery::Queued);
        }
        assert_eq!(preview.borrow().as_deref(), Some(&frame(99)));
        let ended = feed.ended();
        assert_eq!(*ended.borrow(), None);
        sink.clone().end(SourceEnd::Closed);
        assert_eq!(*ended.borrow(), Some(SourceEnd::Closed));
        feed.close();
        assert_eq!(sink.push(frame(100)), Delivery::Closed);
        // Said once: what follows the closing is not another reason.
        sink.end(SourceEnd::Interrupted);
        assert_eq!(*ended.borrow(), Some(SourceEnd::Closed));
    }

    #[test]
    fn audio_is_written_by_whole_stereo_pairs() {
        let (mut sink, mut queue) = audio_queue();
        assert_eq!(sink.write(&[0.1, 0.2, 0.3]), 1);
        assert_eq!(queue.samples.slots(), 2);
        let filler = vec![0.0; AUDIO_RING_SAMPLES * 2];
        let written = sink.write(&filler);
        assert_eq!(written * 2 + 2, AUDIO_RING_SAMPLES);
        assert_eq!(sink.write(&[0.5, 0.5]), 0);
        assert_eq!(queue.samples.pop(), Ok(0.1));
        queue.clear();
        assert_eq!(queue.samples.slots(), 0);
        assert!(!sink.is_closed());
        drop(queue);
        assert!(sink.is_closed());
    }
}
