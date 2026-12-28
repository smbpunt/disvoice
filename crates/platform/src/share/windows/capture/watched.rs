//! The shared source, and what tells that it is gone (F555).
//!
//! `Closed` of a capture item only comes through the dispatcher queue of the
//! thread that created the item: without one, the system never says anything
//! (T228). Windows 10 also refuses that another thread reads the item
//! (`RPC_E_WRONG_THREAD`, T230). The capture thread therefore has its own
//! queue, and creates, reads, starts and releases the item itself: [`Watched`]
//! never gives it away, and cannot leave its thread. A window that its
//! application only hides is not closed for the system: the capture thread
//! looks at it itself ([`Presence`]).

use std::marker::PhantomData;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use disvoice_client_core::media::MediaError;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::SizeInt32;
use windows::System::{DispatcherQueue, DispatcherQueueController};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
};
use windows::Win32::UI::WindowsAndMessaging::{IsHungAppWindow, IsWindowVisible};
use windows::core::IInspectable;

use super::super::com::failed;
use super::super::picker::Target;
use super::super::presence::{LOOK_EVERY, Look, Presence};
use super::messages::wait_for;
use super::stop::{Stop, StopReason, Stopped};

/// Maximum wait for the queue to end.
const QUEUE_END_WAIT: Duration = Duration::from_millis(500);

/// Keeps what holds it on the thread that created it: the `windows` crate lets
/// any object of the system go to another one.
pub(super) type OneThread = PhantomData<*const ()>;

/// Dispatcher queue of this thread, ended when dropped. It only advances while
/// the thread handles its messages (`messages.rs`).
struct Queue {
    controller: DispatcherQueueController,
    _here: OneThread,
}

impl Queue {
    /// This thread must have none yet.
    fn here() -> Result<Self, MediaError> {
        let options = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            // The thread is already in its apartment.
            apartmentType: DQTAT_COM_NONE,
        };
        // SAFETY: complete options, passed by value, with their own size. The
        // queue belongs to this thread, which ends it itself (`Drop`, on the
        // same thread: `Queue` is not `Send`).
        let controller = unsafe { CreateDispatcherQueueController(options) }
            .map_err(failed("CreateDispatcherQueueController"))?;
        Ok(Self {
            controller,
            _here: PhantomData,
        })
    }

    /// Ends the queue, and waits for it: its last messages are for this thread.
    fn end(&self) -> windows::core::Result<()> {
        let (ended, over) = channel();
        let told = TypedEventHandler::<DispatcherQueue, IInspectable>::new(move |_, _| {
            let _ = ended.send(());
            Ok(())
        });
        let followed = self
            .controller
            .DispatcherQueue()
            .and_then(|queue| queue.ShutdownCompleted(&told));
        // Even if nothing will say that it is over.
        self.controller.ShutdownQueueAsync()?;
        followed?;
        if wait_for(QUEUE_END_WAIT, &[], || over.try_recv().ok()).is_none() {
            tracing::debug!("dispatcher queue slow to end: not waited for");
        }
        Ok(())
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        if let Err(error) = self.end() {
            tracing::debug!("dispatcher queue not ended: {error}");
        }
    }
}

/// Item to capture, whose end is followed until it is dropped. Every operation
/// on the item is here.
pub(super) struct Watched {
    item: GraphicsCaptureItem,
    closed: i64,
    /// The window to look at; a screen has none.
    window: Option<isize>,
    /// After the item, whose events it brings. Keeps it on this thread.
    _queue: Queue,
}

impl Watched {
    /// Creates the item of `target`; `stop` is told when the system says that
    /// it is gone, once this thread handles its messages.
    pub(super) fn new(target: &Target, stop: Stop) -> Result<Self, MediaError> {
        let queue = Queue::here()?;
        let window = match target {
            Target::Monitor { .. } => None,
            Target::Window { hwnd, .. } => Some(*hwnd),
        };
        let item = create_item(target)?;
        let gone = TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
            stop.tell(StopReason::SourceClosed);
            Ok(())
        });
        let closed = item.Closed(&gone).map_err(failed("Closed"))?;
        Ok(Self {
            item,
            closed,
            window,
            _queue: queue,
        })
    }

    /// Size of the source now.
    pub(super) fn size(&self) -> Result<SizeInt32, MediaError> {
        self.item.Size().map_err(failed("source size"))
    }

    /// Session, not started, that brings its images into `pool`.
    pub(super) fn session(
        &self,
        pool: &Direct3D11CaptureFramePool,
    ) -> Result<GraphicsCaptureSession, MediaError> {
        pool.CreateCaptureSession(&self.item)
            .map_err(failed("CreateCaptureSession"))
    }

    /// Waits for the end of the capture: what `stopped` says, or the window
    /// that is no longer shown.
    pub(super) fn wait(&self, stopped: &Stopped) -> StopReason {
        let start = Instant::now();
        let mut presence = Presence::default();
        loop {
            if let Some(reason) = stopped.wait(LOOK_EVERY) {
                return reason;
            }
            if let Some(window) = self.window
                && presence.is_over(look_at(window), start.elapsed())
            {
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
