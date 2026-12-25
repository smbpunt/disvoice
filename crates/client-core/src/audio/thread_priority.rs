//! Priority of our audio threads under Windows, where a game that takes the
//! whole processor would hold them back: the processing thread mixes what the
//! speaker plays, so it needs as much as the callbacks, whose priority cpal
//! raises itself (`realtime` feature); so does the "Advanced" reducer, once
//! built, since the processing thread waits for it.
//!
//! They join the "Audio" task of the system's multimedia scheduler
//! (MMCSS), as cpal's do. That priority is bounded: the system keeps a share
//! of the processor for the other threads, and lowers one that used up its
//! quota. A thread that allocates, or that computes for longer than expected,
//! therefore cannot starve the machine, unlike a fixed "time critical" one.
//!
//! Elsewhere nothing changes: macOS already favours the callbacks, and
//! Linux would need a system library (D-Bus).

/// Runs `work` on this thread with the priority of audio processing, or with
/// its own if the system refuses.
#[cfg(windows)]
pub(super) fn raised(work: impl FnOnce()) {
    use audio_thread_priority::{
        demote_current_thread_from_real_time as lower, promote_current_thread_to_real_time as raise,
    };
    // Length of the calls unknown: Windows does not use it.
    raised_by(|| raise(0, super::SAMPLE_RATE), lower, work);
}

/// Runs `work` on this thread.
#[cfg(not(windows))]
pub(super) fn raised(work: impl FnOnce()) {
    work();
}

/// Runs `work` between `raise` and `lower`; a refusal never prevents it.
#[cfg(any(windows, test))]
fn raised_by<Raised, Refusal: std::fmt::Display>(
    raise: impl FnOnce() -> Result<Raised, Refusal>,
    lower: impl FnOnce(Raised) -> Result<(), Refusal>,
    work: impl FnOnce(),
) {
    let raised = raise()
        .inspect_err(|refusal| tracing::warn!("audio thread at normal priority: {refusal}"))
        .ok();
    work();
    if let Some(Err(refusal)) = raised.map(lower) {
        tracing::debug!("priority of the audio thread not restored: {refusal}");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Order of the calls, the system granting the priority or not.
    fn calls(granted: Result<u8, &'static str>, restored: Result<(), &'static str>) -> Vec<String> {
        let calls = RefCell::new(Vec::new());
        let note = |call: String| calls.borrow_mut().push(call);
        raised_by(
            || {
                note("raise".into());
                granted
            },
            |handle| {
                note(format!("lower {handle}"));
                restored
            },
            || note("work".into()),
        );
        calls.into_inner()
    }

    #[test]
    fn the_priority_lasts_as_long_as_the_work() {
        assert_eq!(calls(Ok(7), Ok(())), ["raise", "work", "lower 7"]);
        assert_eq!(calls(Ok(7), Err("no")), ["raise", "work", "lower 7"]);
    }

    /// Without the service of the system, the voice goes on as before.
    #[test]
    fn a_refused_priority_does_not_prevent_the_work() {
        assert_eq!(calls(Err("no service"), Ok(())), ["raise", "work"]);
    }

    /// Windows does grant the priority, and takes it back.
    #[cfg(windows)]
    #[test]
    fn windows_grants_the_priority() {
        use audio_thread_priority::{
            demote_current_thread_from_real_time, promote_current_thread_to_real_time,
        };
        let raised = promote_current_thread_to_real_time(0, crate::audio::SAMPLE_RATE);
        demote_current_thread_from_real_time(raised.unwrap()).unwrap();
    }

    /// The real call, whatever the machine answers.
    #[test]
    fn the_work_is_done_once_on_the_same_thread() {
        let mut threads = Vec::new();
        raised(|| threads.push(std::thread::current().id()));
        assert_eq!(threads, [std::thread::current().id()]);
    }
}
