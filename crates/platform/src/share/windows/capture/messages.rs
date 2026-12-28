//! Messages of the capture thread: its dispatcher queue lives on them
//! (`watched.rs`), so every wait of this thread handles them.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HANDLE, WAIT_FAILED};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT,
};

/// Between two tries when the system refuses to wait.
const REFUSED_WAIT: Duration = Duration::from_millis(20);

/// Handles the messages of this thread until `done` answers, for `at_most`.
/// `done` is asked again after each message, and each time one of `signals`
/// is raised.
pub(super) fn wait_for<T>(
    at_most: Duration,
    signals: &[HANDLE],
    mut done: impl FnMut() -> Option<T>,
) -> Option<T> {
    let start = Instant::now();
    loop {
        dispatch_messages();
        if let Some(answer) = done() {
            return Some(answer);
        }
        let left = at_most.saturating_sub(start.elapsed());
        if left.is_zero() {
            return None;
        }
        // Rounded up: never a wait of zero, repeated until the end.
        let milliseconds = u32::try_from(left.as_millis() + 1).unwrap_or(u32::MAX - 1);
        // SAFETY: `signals` are handles that the caller keeps open during this
        // call, and the slice outlives it. Nothing else is given.
        let woken = unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(signals),
                milliseconds,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if woken == WAIT_FAILED {
            std::thread::sleep(left.min(REFUSED_WAIT));
        }
    }
}

/// Handles the messages that wait for this thread.
fn dispatch_messages() {
    let mut message = MSG::default();
    // SAFETY: messages of this thread alone, read into a live local and given
    // back to the system unchanged. The thread has no window of its own: only
    // the hidden one of its dispatcher queue gets them.
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    }
}
