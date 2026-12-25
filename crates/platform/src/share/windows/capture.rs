//! Capture of a screen or window through Windows.Graphics.Capture
//! ([`ScreenSource`], F117, F121): visible cursor, frames at the requested
//! rate, brought to the requested size (proportions kept, never
//! enlarged), converted to NV12 and pushed into memory.
//!
//! One thread per capture: it enters the COM apartment, creates the session
//! and waits for the stop order. Frames arrive on a system thread
//! ("free-threaded" pool) and are converted there. The capture stops
//! when the source is dropped, when the pipeline closes its queue, when the
//! shared window closes (or the screen is unplugged), or when the
//! graphics device is lost.
//!
//! These last two endings are told to the pipeline (`FrameSink::end`).
//! Each source has its own thread, device and session: starting one never
//! touches another (F456).

mod frames;
mod session;

use std::sync::mpsc::{Receiver, Sender, channel};

use disvoice_client_core::media::{CaptureRequest, FrameSink, MediaError, ScreenSource};
use disvoice_protocol::ShareSource;
use windows::Graphics::Capture::GraphicsCaptureSession;

use self::session::Capture;
use super::com::{ComApartment, ComThread, Ready};
use super::picker::Target;

/// Is Windows.Graphics.Capture there (Windows 10 1903 and later, excluding
/// server editions without a desktop)?
pub(super) fn is_supported() -> bool {
    // Asked for from any thread, most often outside COM.
    crate::com::keep_multithreaded()
        .and_then(|()| GraphicsCaptureSession::IsSupported())
        .unwrap_or(false)
}

/// Why a capture stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StopReason {
    /// The source was dropped or restarted.
    Dropped,
    /// The pipeline closed its queue.
    SinkClosed,
    /// The shared window closed, or the screen was unplugged.
    SourceClosed,
    /// The graphics device was lost.
    DeviceLost,
}

/// Chosen screen or window, captured from `start`.
pub(super) struct WindowsScreen {
    target: Target,
    kind: ShareSource,
    running: Option<Running>,
}

/// Capture thread in progress.
struct Running {
    /// Stop order (the system handlers keep a copy
    /// to stop as well).
    stop: Sender<StopReason>,
    _thread: ComThread,
}

impl WindowsScreen {
    pub(super) fn new(target: Target, kind: ShareSource) -> Self {
        Self {
            target,
            kind,
            running: None,
        }
    }
}

impl ScreenSource for WindowsScreen {
    fn kind(&self) -> ShareSource {
        self.kind
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        // A capture already running is stopped before the new one.
        self.running = None;
        let (stop, stopped) = channel::<StopReason>();
        let target = self.target.clone();
        let handler_stop = stop.clone();
        // Start too slow: the caller gave up, the thread sees it when
        // sending its signal and stops the capture at once.
        let thread = ComThread::spawn("capture d'écran", move |ready| {
            run(target, request, (sink, handler_stop), &stopped, ready);
        })?;
        self.running = Some(Running {
            stop,
            _thread: thread,
        });
        Ok(())
    }

    fn again(&self) -> Box<dyn ScreenSource> {
        Box::new(Self::new(self.target.clone(), self.kind))
    }
}

/// Capture thread body: COM, session, waiting for the stop, closing.
fn run(
    target: Target,
    request: CaptureRequest,
    (sink, handler_stop): (FrameSink, Sender<StopReason>),
    stopped: &Receiver<StopReason>,
    ready: &Ready,
) {
    // Kept to tell the pipeline that the source stopped on its own.
    let ended = sink.clone();
    let started = ComApartment::multithreaded()
        .and_then(|com| Ok((com, Capture::start(&target, request, sink, handler_stop)?)));
    let (_com, capture) = match started {
        Ok(parts) => parts,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if ready.send(Ok(())).is_err() {
        capture.stop();
        return;
    }
    // A message, or all senders gone: end.
    match stopped.recv().unwrap_or(StopReason::Dropped) {
        StopReason::SourceClosed => {
            tracing::warn!("share source closed (window closed or screen unplugged)");
            ended.end();
        }
        StopReason::DeviceLost => {
            tracing::warn!("share stopped: graphics device lost");
            ended.end();
        }
        StopReason::Dropped | StopReason::SinkClosed => {}
    }
    capture.stop();
}

impl Drop for Running {
    fn drop(&mut self) {
        // Stop order; the `_thread` field then waits for the thread to end.
        let _ = self.stop.send(StopReason::Dropped);
    }
}
