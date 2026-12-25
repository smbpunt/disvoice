//! Capture of the chosen screen or window, through ScreenCaptureKit: full-range
//! NV12 (`420f`) with the cursor, scaled by the system
//! (1080p at most by default), at the requested rate.
//!
//! Still screen: ScreenCaptureKit then only returns "idle" frames
//! with no content. The last frame is given again once per second, so
//! that a keyframe requested by an arriving viewer can go out
//! ([`Pacer`], pure logic).
//!
//! Stop: dropping the source stops the capture ([`Running`]), then drops the
//! stream. The callback is an object retained by the `screencapturekit`
//! Swift bridge while a call is in progress: nothing it
//! uses is freed from under it.

use std::ptr::NonNull;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use disvoice_client_core::media::{
    CaptureRequest, Delivery, FrameSink, FrameSize, MAX_DIMENSION, MediaError, ScreenSource,
};
use disvoice_protocol::ShareSource;
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use screencapturekit::cm::SCFrameStatus;
use screencapturekit::prelude::*;
use screencapturekit::stream::delegate_trait::StreamCallbacks;

use super::{cf, pixels};

/// Delay after which a still screen gives its last frame again.
const IDLE_REPEAT: Duration = Duration::from_secs(1);

/// Frames waiting in ScreenCaptureKit (5: value from the T20 prototype).
const QUEUE_DEPTH: u32 = 5;

/// `kCMTimeFlags_Valid`.
const TIME_VALID: u32 = 1;

/// What the user chose in the picker.
pub(crate) struct Selection {
    pub(crate) filter: SCContentFilter,
    pub(crate) kind: ShareSource,
    /// Size of the source, in pixels.
    pub(crate) pixel_size: (u32, u32),
}

/// Started stream; stops it when dropped (blocks for the duration of the stop:
/// the pipeline drops its sources outside Tokio tasks).
pub(crate) struct Running(SCStream);

impl Running {
    /// Creates a stream on the selection and starts it; `outputs` plugs
    /// its callbacks into it. A system error that stops it afterwards
    /// (permission withdrawn, the system's "Stop sharing") or the end of
    /// the shared window is logged, then `stopped` is called (from a system
    /// thread, once or more).
    pub(crate) fn start(
        selection: &Selection,
        config: &SCStreamConfiguration,
        name: &'static str,
        outputs: impl FnOnce(&mut SCStream) -> Result<(), SCError>,
        stopped: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, MediaError> {
        let stopped = Arc::new(stopped);
        let closed = Arc::clone(&stopped);
        let ends = ends_when_inactive(selection.kind);
        let callbacks = StreamCallbacks::new()
            .on_error(move |error| {
                tracing::warn!("{name} capture stopped by the system: {error}");
                stopped();
            })
            .on_inactive(move || {
                if ends {
                    tracing::info!("{name} capture: the shared window closed");
                    closed();
                }
            });
        let mut stream = SCStream::new_with_delegate(&selection.filter, config, callbacks)
            .map_err(|error| capture_error("création du flux", error))?;
        outputs(&mut stream).map_err(|error| capture_error("sortie du flux", error))?;
        stream
            .start_capture()
            .map_err(|error| capture_error("démarrage de la capture", error))?;
        Ok(Self(stream))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Err(error) = self.0.stop_capture() {
            tracing::debug!("capture stop: {error}");
        }
    }
}

/// Does a stream that became inactive (macOS 15.2) end its source? The
/// system says so when every window it shows has closed: the end of a
/// shared window (F452), but not that of a screen left without windows.
fn ends_when_inactive(kind: ShareSource) -> bool {
    match kind {
        ShareSource::Window => true,
        ShareSource::Screen => false,
    }
}

/// ScreenCaptureKit error.
fn capture_error(context: &str, error: impl std::fmt::Display) -> MediaError {
    MediaError::Unavailable(format!("{context} : {error}"))
}

/// Size of the frames: that of the source brought within `max_size` while keeping
/// its proportions, without enlarging, each side rounded down to even
/// (F121). The reduction is done on the raw size: bounding each side
/// first would distort a source larger than [`MAX_DIMENSION`].
pub(crate) fn output_size(
    pixel_size: (u32, u32),
    max_size: FrameSize,
) -> Result<FrameSize, MediaError> {
    let (width, height) = (
        u64::from(pixel_size.0.max(1)),
        u64::from(pixel_size.1.max(1)),
    );
    let (max_width, max_height) = (u64::from(max_size.width()), u64::from(max_size.height()));
    let (width, height) = if width <= max_width && height <= max_height {
        (width, height)
    } else if width * max_height >= height * max_width {
        // Width is the most constrained side.
        (max_width, height * max_width / width)
    } else {
        (width * max_height / height, max_height)
    };
    // Bounded by `max_size`, hence by `MAX_DIMENSION`: the conversion fits.
    let even = |side: u64| (u32::try_from(side).unwrap_or(MAX_DIMENSION) & !1).max(2);
    FrameSize::new(even(width), even(height))
}

/// Minimum interval between two frames: 1 / (rate + 1). With
/// 1 / rate, ScreenCaptureKit returns 29.2 frames per second for 30 (T20).
pub(crate) fn frame_interval(frame_rate: u32) -> CMTime {
    CMTime {
        value: 1,
        timescale: i32::try_from(frame_rate.max(1)).unwrap_or(i32::MAX - 1) + 1,
        flags: TIME_VALID,
        epoch: 0,
    }
}

/// What ScreenCaptureKit says about a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Captured {
    /// A new frame.
    New,
    /// Nothing changed on screen.
    Idle,
    /// Other state (frame in progress, suspended, stop): nothing to do.
    Other,
}

/// What to do with a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Read the new frame and push it.
    Read,
    /// Give the last frame again.
    Repeat,
    /// Nothing.
    Skip,
}

/// Clock and pacing of a capture, pure logic: instants counted from
/// the first frame, last frame given again on a still screen, stop
/// when the pipeline no longer wants frames.
#[derive(Debug, Default)]
pub(crate) struct Pacer {
    /// Instant of the first frame, in nanoseconds of the stream clock.
    first: Option<i128>,
    last_pushed: Option<Duration>,
    closed: bool,
}

impl Pacer {
    /// Instant of a sample since the first frame.
    pub(crate) fn elapsed(&mut self, nanos: i128) -> Duration {
        let first = *self.first.get_or_insert(nanos);
        Duration::from_nanos(u64::try_from(nanos - first).unwrap_or(0))
    }

    /// What to do with a sample that arrived at `timestamp`.
    pub(crate) fn action(&self, captured: Captured, timestamp: Duration) -> Action {
        match captured {
            _ if self.closed => Action::Skip,
            Captured::New => Action::Read,
            Captured::Idle
                if self
                    .last_pushed
                    .is_some_and(|last| timestamp >= last + IDLE_REPEAT) =>
            {
                Action::Repeat
            }
            Captured::Idle | Captured::Other => Action::Skip,
        }
    }

    /// A frame pushed at `timestamp` became `delivery`.
    pub(crate) fn pushed(&mut self, timestamp: Duration, delivery: Delivery) {
        self.last_pushed = Some(timestamp);
        self.closed = delivery == Delivery::Closed;
    }
}

/// ScreenCaptureKit screen source.
pub(crate) struct MacScreen {
    selection: Arc<Selection>,
    stream: Option<Running>,
}

impl MacScreen {
    pub(crate) fn new(selection: Arc<Selection>) -> Self {
        Self {
            selection,
            stream: None,
        }
    }
}

impl ScreenSource for MacScreen {
    fn kind(&self) -> ShareSource {
        self.selection.kind
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        // A second start first stops the first stream.
        self.stream = None;
        let size = output_size(self.selection.pixel_size, request.max_size)?;
        let config = SCStreamConfiguration::new()
            .with_width(size.width())
            .with_height(size.height())
            .with_pixel_format(PixelFormat::YCbCr_420f)
            .with_shows_cursor(true)
            .with_queue_depth(QUEUE_DEPTH)
            .with_minimum_frame_interval(&frame_interval(request.frame_rate))
            .with_preserves_aspect_ratio(true)
            .map_err(|error| capture_error("configuration", error))?;
        // Stream stopped by the system: the share stops and announces it.
        let ended = sink.clone();
        let state = Mutex::new(VideoState {
            sink,
            pacer: Pacer::default(),
            last: None,
        });
        let outputs = |stream: &mut SCStream| {
            let handler = move |sample: CMSampleBuffer, _| on_frame(&state, &sample);
            stream
                .add_output_handler(handler, SCStreamOutputType::Screen)
                .map(drop)
        };
        let running = Running::start(&self.selection, &config, "image", outputs, move || {
            ended.end();
        })?;
        self.stream = Some(running);
        Ok(())
    }

    fn again(&self) -> Box<dyn ScreenSource> {
        Box::new(Self::new(Arc::clone(&self.selection)))
    }
}

/// Last captured frame, kept retained (no copy on each frame).
struct LastImage(CFRetained<CVPixelBuffer>);

// SAFETY: a `CVPixelBuffer` is a CF object with an atomic counter; it is
// only read (locked for reading) under the `VideoState` lock.
unsafe impl Send for LastImage {}

/// State of the video callback (called on a serial system queue, not in
/// real time: the lock is never contended).
struct VideoState {
    sink: FrameSink,
    pacer: Pacer,
    last: Option<LastImage>,
}

fn on_frame(state: &Mutex<VideoState>, sample: &CMSampleBuffer) {
    let Ok(mut state) = state.lock() else {
        return;
    };
    let pts = sample.presentation_timestamp();
    let Some(nanos) = cf::nanos(pts.value, pts.timescale, pts.flags & TIME_VALID != 0) else {
        return;
    };
    let timestamp = state.pacer.elapsed(nanos);
    let captured = match sample.frame_status() {
        Some(SCFrameStatus::Complete) => Captured::New,
        Some(SCFrameStatus::Idle) => Captured::Idle,
        _ => Captured::Other,
    };
    match state.pacer.action(captured, timestamp) {
        Action::Read => state.last = retain_image(sample),
        Action::Repeat => {}
        Action::Skip => return,
    }
    let Some(image) = &state.last else {
        return;
    };
    match pixels::read_frame(&image.0, timestamp) {
        Ok(frame) => {
            let delivery = state.sink.push(frame);
            state.pacer.pushed(timestamp, delivery);
        }
        Err(error) => tracing::debug!("unreadable captured frame: {error}"),
    }
}

/// Retains a sample's frame.
fn retain_image(sample: &CMSampleBuffer) -> Option<LastImage> {
    let image = NonNull::new(sample.image_buffer_ptr_borrowed().cast::<CVPixelBuffer>())?;
    // SAFETY: buffer lent (+0) by the sample, alive during the call;
    // retained here (+1), released by `CFRetained`.
    Some(LastImage(unsafe { CFRetained::retain(image) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pacer_reads_new_frames_and_repeats_an_idle_screen_once_a_second() {
        let mut pacer = Pacer::default();
        let start = pacer.elapsed(5_000_000_000);
        assert_eq!(start, Duration::ZERO);
        assert_eq!(pacer.elapsed(5_500_000_000), Duration::from_millis(500));
        // Nothing to give again before the first frame.
        assert_eq!(
            pacer.action(Captured::Idle, Duration::from_secs(9)),
            Action::Skip
        );
        assert_eq!(pacer.action(Captured::New, start), Action::Read);
        pacer.pushed(Duration::from_secs(4), Delivery::Queued);
        let soon = Duration::from_millis(4_999);
        assert_eq!(pacer.action(Captured::Idle, soon), Action::Skip);
        let later = Duration::from_secs(5);
        assert_eq!(pacer.action(Captured::Idle, later), Action::Repeat);
        assert_eq!(pacer.action(Captured::Other, later), Action::Skip);
        // A lost frame (encoder behind) stops nothing.
        pacer.pushed(later, Delivery::Queued);
        assert_eq!(pacer.action(Captured::New, later), Action::Read);
    }

    #[test]
    fn the_pacer_stops_once_the_share_is_closed() {
        let mut pacer = Pacer::default();
        pacer.pushed(Duration::ZERO, Delivery::Closed);
        assert_eq!(pacer.action(Captured::New, Duration::ZERO), Action::Skip);
        assert_eq!(
            pacer.action(Captured::Idle, Duration::from_secs(9)),
            Action::Skip
        );
    }

    #[test]
    fn a_closed_window_ends_the_share_an_empty_screen_does_not() {
        assert!(ends_when_inactive(ShareSource::Window));
        assert!(!ends_when_inactive(ShareSource::Screen));
    }

    #[test]
    fn the_source_is_scaled_down_never_up() {
        let cases = [
            // 5K screen and Pro Display XDR: exact 16/9, larger than 4096.
            ((5120, 2880), (1920, 1080)),
            ((6016, 3384), (1920, 1080)),
            // 16-inch Retina: the height decides.
            ((3456, 2234), (1670, 1080)),
            // Very narrow, very tall windows.
            ((100, 3000), (36, 1080)),
            ((3, 3000), (2, 1080)),
            ((9000, 9000), (1080, 1080)),
            // Smaller than the limit: kept, brought down to even.
            ((1281, 721), (1280, 720)),
            ((1, 1), (2, 2)),
        ];
        for (source, (width, height)) in cases {
            assert_eq!(
                output_size(source, FrameSize::FULL_HD).unwrap(),
                FrameSize::new(width, height).unwrap(),
                "source {source:?}"
            );
        }
    }

    #[test]
    fn the_interval_leaves_room_for_the_requested_rate() {
        let interval = frame_interval(30);
        assert_eq!((interval.value, interval.timescale), (1, 31));
        assert_eq!(frame_interval(0).timescale, 2);
    }
}
