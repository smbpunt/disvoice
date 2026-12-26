//! The shared source, and what tells that it is gone (F555).
//!
//! `Closed` of a capture item only comes through the dispatcher queue of the
//! thread that created the item: without one, the system never says anything
//! (T228). The item is therefore created on a thread that the system keeps for
//! this queue. A window that its application only hides is not closed for the
//! system: the capture thread looks at it itself ([`Presence`]).

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, sync_channel};
use std::time::{Duration, Instant};

use disvoice_client_core::media::MediaError;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::GraphicsCaptureItem;
use windows::System::{DispatcherQueueController, DispatcherQueueHandler};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, IsWindowVisible};
use windows::core::IInspectable;

use super::super::com::failed;
use super::super::picker::Target;
use super::super::presence::{LOOK_EVERY, Look, Presence};
use super::StopReason;

/// Maximum wait for the thread of the queue to create the item.
const CREATION_WAIT: Duration = Duration::from_secs(3);

/// Dispatcher queue on its own thread, ended when dropped.
struct Queue(DispatcherQueueController);

impl Queue {
    fn start() -> Result<Self, MediaError> {
        DispatcherQueueController::CreateOnDedicatedThread()
            .map(Self)
            .map_err(failed("DispatcherQueueController"))
    }

    /// Runs `work` on the thread of the queue, and waits for its result.
    fn run<T: Send + 'static>(
        &self,
        work: impl Fn() -> Result<T, MediaError> + Send + 'static,
    ) -> Result<T, MediaError> {
        let (done, result) = sync_channel(1);
        let handler = DispatcherQueueHandler::new(move || {
            let _ = done.try_send(work());
            Ok(())
        });
        self.0
            .DispatcherQueue()
            .and_then(|queue| queue.TryEnqueue(&handler))
            .map_err(failed("DispatcherQueue"))?;
        // Refused by the queue, `work` is dropped with its end of the channel.
        drop(handler);
        result
            .recv_timeout(CREATION_WAIT)
            .map_err(|_| MediaError::Unavailable("dispatcher queue: no answer".into()))?
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        if let Err(error) = self.0.ShutdownQueueAsync() {
            tracing::debug!("dispatcher queue not ended: {error}");
        }
    }
}

/// Item to capture, whose end is followed until it is dropped.
pub(super) struct Watched {
    pub(super) item: GraphicsCaptureItem,
    closed: i64,
    /// The window to look at; a screen has none.
    window: Option<isize>,
    /// After the item, whose events it brings.
    _queue: Queue,
}

impl Watched {
    /// Creates the item of `target`; `stop` is told when the system says that
    /// it is gone.
    pub(super) fn new(target: &Target, stop: Sender<StopReason>) -> Result<Self, MediaError> {
        let queue = Queue::start()?;
        let window = match target {
            Target::Monitor { .. } => None,
            Target::Window { hwnd, .. } => Some(*hwnd),
        };
        let target = target.clone();
        let (item, closed) = queue.run(move || {
            let item = create_item(&target)?;
            let stop = stop.clone();
            let gone = TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
                let _ = stop.send(StopReason::SourceClosed);
                Ok(())
            });
            let closed = item.Closed(&gone).map_err(failed("Closed"))?;
            Ok((item, closed))
        })?;
        Ok(Self {
            item,
            closed,
            window,
            _queue: queue,
        })
    }

    /// Waits for the end of the capture: what `stopped` says, or the window
    /// that is no longer shown.
    pub(super) fn wait(&self, stopped: &Receiver<StopReason>) -> StopReason {
        let Some(window) = self.window else {
            return stopped.recv().unwrap_or(StopReason::Dropped);
        };
        let start = Instant::now();
        let mut presence = Presence::default();
        loop {
            match stopped.recv_timeout(LOOK_EVERY) {
                Ok(reason) => return reason,
                Err(RecvTimeoutError::Disconnected) => return StopReason::Dropped,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if presence.is_over(look_at(window), start.elapsed()) {
                return StopReason::SourceClosed;
            }
        }
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let _ = self.item.RemoveClosed(self.closed);
    }
}

fn look_at(window: isize) -> Look {
    let window = HWND(window as *mut _);
    // SAFETY: both accept any value; a window that no longer exists is neither
    // visible nor frozen.
    let (visible, frozen) = unsafe { (IsWindowVisible(window), IsHungAppWindow(window)) };
    Look::new(visible.as_bool(), frozen.as_bool())
}

fn create_item(target: &Target) -> Result<GraphicsCaptureItem, MediaError> {
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .map_err(failed("GraphicsCaptureItem factory"))?;
    // SAFETY: screen handle found at opening, or window verified
    // at opening; a handle that has become invalid makes the call fail,
    // nothing more.
    unsafe {
        match target {
            Target::Monitor { handle } => interop
                .CreateForMonitor(HMONITOR(*handle as *mut _))
                .map_err(failed("CreateForMonitor")),
            Target::Window { hwnd, .. } => interop
                .CreateForWindow(HWND(*hwnd as *mut _))
                .map_err(failed("CreateForWindow")),
        }
    }
}
