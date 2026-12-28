//! Why a capture stops, told to its thread from any other one. That thread
//! waits for its messages too: an event of the system wakes it at once.

use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use disvoice_client_core::media::{MediaError, SourceEnd};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};

use super::super::com::failed;
use super::super::picker::Target;
use super::messages::wait_for;

/// Why a capture stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StopReason {
    /// The source was dropped or restarted.
    Dropped,
    /// The pipeline closed its queue.
    SinkClosed,
    /// The shared window is no longer there, or the screen was unplugged.
    SourceClosed,
    /// The graphics device was lost.
    DeviceLost,
}

impl StopReason {
    /// What the pipeline is told of it: nothing if it asked for it.
    pub(super) fn told(self, target: &Target) -> Option<SourceEnd> {
        match (self, target) {
            (Self::Dropped | Self::SinkClosed, _) => None,
            (Self::SourceClosed, Target::Window { .. }) => Some(SourceEnd::Closed),
            (Self::SourceClosed, Target::Monitor { .. }) | (Self::DeviceLost, _) => {
                Some(SourceEnd::Interrupted)
            }
        }
    }
}

/// Stops the capture, from any thread.
#[derive(Clone)]
pub(super) struct Stop {
    reasons: Sender<StopReason>,
    raised: Arc<OwnedHandle>,
}

/// The other end, for the capture thread.
pub(super) struct Stopped {
    reasons: Receiver<StopReason>,
    raised: Arc<OwnedHandle>,
}

/// The two ends of the stop of one capture.
pub(super) fn stop_order() -> Result<(Stop, Stopped), MediaError> {
    // SAFETY: event without a name nor particular rights, off at first, that
    // goes off by itself once it has woken the thread.
    let event =
        unsafe { CreateEventW(None, false, false, None) }.map_err(failed("CreateEventW"))?;
    // SAFETY: handle just created, which nothing else owns: closed once, when
    // both ends are gone.
    let raised = Arc::new(unsafe { OwnedHandle::from_raw_handle(event.0) });
    let (sender, reasons) = channel();
    let stop = Stop {
        reasons: sender,
        raised: Arc::clone(&raised),
    };
    Ok((stop, Stopped { reasons, raised }))
}

impl Stop {
    /// Never waits; no effect once the capture is over.
    pub(super) fn tell(&self, reason: StopReason) {
        // Before the event: the thread it wakes finds the reason.
        let _ = self.reasons.send(reason);
        // SAFETY: event that `self` keeps open.
        if let Err(error) = unsafe { SetEvent(HANDLE(self.raised.as_raw_handle())) } {
            tracing::debug!("capture thread not woken: {error}");
        }
    }
}

impl Stopped {
    /// Handles the messages of this thread until it is told to stop, for
    /// `at_most`.
    pub(super) fn wait(&self, at_most: Duration) -> Option<StopReason> {
        let raised = [HANDLE(self.raised.as_raw_handle())];
        wait_for(at_most, &raised, || match self.reasons.try_recv() {
            Ok(reason) => Some(reason),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(StopReason::Dropped),
        })
    }
}
