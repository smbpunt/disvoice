//! Borders of the share chain with the system (F129): capture of
//! the screen or a window, share sound, H.264 encoder and decoder.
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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};

use disvoice_protocol::ShareSource;
use rtrb::{Producer, RingBuffer};
use tokio::sync::watch;

use super::MediaError;
use super::frame::{EncodedFrame, FrameKind, FrameSize, VideoFrame};
use super::pacing::EncoderTarget;

/// Captured images awaiting encoding: beyond that, the most recent is
/// lost (the encoder is late, no point keeping more).
const FRAME_QUEUE: usize = 2;

/// Share sound buffered between the system callback and the Opus
/// encoder: 200 ms of stereo at 48 kHz.
const AUDIO_RING_SAMPLES: usize = 2 * 48_000 / 5;

/// What became of an image pushed into a [`FrameSink`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// The image awaits the encoder.
    Queued,
    /// The encoder is late: the image is lost.
    Dropped,
    /// The share is over: the source may stop.
    Closed,
}

/// Where a [`ScreenSource`] pushes its images. Never blocks: the queue
/// is bounded and does not wait for room (a full queue loses the image).
/// Callable from a capture system callback, which is not a real-time
/// audio callback: the standard library queue may take a brief lock there,
/// and the image arrives already allocated.
#[derive(Debug, Clone)]
pub struct FrameSink {
    frames: SyncSender<VideoFrame>,
    dropped: Arc<AtomicU64>,
    ended: Arc<watch::Sender<bool>>,
}

impl FrameSink {
    /// Pushes a captured image.
    pub fn push(&self, frame: VideoFrame) -> Delivery {
        match self.frames.try_send(frame) {
            Ok(()) => Delivery::Queued,
            Err(TrySendError::Full(_)) => {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                Delivery::Dropped
            }
            Err(TrySendError::Disconnected(_)) => Delivery::Closed,
        }
    }

    /// The source stopped by itself (window closed, screen
    /// unplugged, stop by the system): the chain then stops the
    /// share and announces it (F124). Callable from any thread,
    /// without waiting; no effect after the share ends.
    pub fn end(&self) {
        self.ended.send_replace(true);
    }
}

/// "Encoder" end of a [`FrameSink`].
pub(crate) struct FrameQueue {
    pub(crate) frames: Receiver<VideoFrame>,
    pub(crate) dropped: Arc<AtomicU64>,
    /// Becomes `true` when the source signals its end ([`FrameSink::end`]).
    pub(crate) ended: watch::Receiver<bool>,
}

/// T165: both ends of a queue, for the prototypes.
pub fn probe_queue() -> (FrameSink, Receiver<VideoFrame>, watch::Receiver<bool>) {
    let (sink, queue) = frame_queue();
    (sink, queue.frames, queue.ended)
}

/// Queue between a source and the encoding thread.
pub(crate) fn frame_queue() -> (FrameSink, FrameQueue) {
    let (frames, receiver) = sync_channel(FRAME_QUEUE);
    let dropped = Arc::new(AtomicU64::new(0));
    let (ended_tx, ended) = watch::channel(false);
    let sink = FrameSink {
        frames,
        dropped: Arc::clone(&dropped),
        ended: Arc::new(ended_tx),
    };
    let queue = FrameQueue {
        frames: receiver,
        dropped,
        ended,
    };
    (sink, queue)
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
    pub(crate) closed: Arc<AtomicBool>,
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
}

/// Share sound (F122): the system's without Disvoice's voice for
/// a screen, that of the window's application alone for a window. Dropping the
/// source stops the capture.
pub trait ShareAudioSource: Send {
    /// Starts the capture: the source writes into `sink` from its own
    /// thread. An error makes the share go out without sound.
    fn start(&mut self, sink: ShareAudioSink) -> Result<(), MediaError>;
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

    #[test]
    fn a_late_encoder_loses_frames_instead_of_blocking_the_source() {
        let (sink, queue) = frame_queue();
        let size = FrameSize::new(2, 2).unwrap();
        let frame = VideoFrame::new(size, ColorRange::Full, Duration::ZERO, vec![0; 6]).unwrap();
        assert_eq!(sink.push(frame.clone()), Delivery::Queued);
        assert_eq!(sink.push(frame.clone()), Delivery::Queued);
        assert_eq!(sink.push(frame.clone()), Delivery::Dropped);
        assert_eq!(queue.dropped.load(Ordering::Relaxed), 1);
        assert!(queue.frames.try_recv().is_ok());
        assert!(!*queue.ended.borrow());
        sink.clone().end();
        assert!(*queue.ended.borrow());
        drop(queue);
        assert_eq!(sink.push(frame), Delivery::Closed);
        // No effect once the share is over.
        sink.end();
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
        assert!(!sink.is_closed());
        queue.closed.store(true, Ordering::Relaxed);
        assert!(sink.is_closed());
    }
}
