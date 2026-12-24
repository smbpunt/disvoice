//! Calls that a frozen window may block for ever (F452): each runs on its
//! own thread, waited for a bounded time. A window whose call has not come
//! back is not asked again until it does: a frozen window holds one
//! thread, not one per refresh, and delays the others only once.

use std::collections::HashSet;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use disvoice_client_core::media::SourceKey;

type Waiting = Arc<Mutex<HashSet<SourceKey>>>;

/// Sources whose call is under way.
#[derive(Default)]
pub(crate) struct Patient {
    waiting: Waiting,
}

/// The call of one source; the source is free again once dropped, even by
/// a panic.
struct Call {
    waiting: Waiting,
    source: SourceKey,
}

fn lock(waiting: &Waiting) -> MutexGuard<'_, HashSet<SourceKey>> {
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Call {
    fn drop(&mut self) {
        lock(&self.waiting).remove(&self.source);
    }
}

impl Patient {
    /// Runs `call` for `source` and waits at most `patience`; `None` if it
    /// takes longer (its result is then dropped), or if the previous call
    /// for this source is still blocked.
    pub(super) fn run<T: Send + 'static>(
        &self,
        source: SourceKey,
        patience: Duration,
        call: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        if !lock(&self.waiting).insert(source) {
            return None;
        }
        let running = Call {
            waiting: Arc::clone(&self.waiting),
            source,
        };
        let (sent, received) = channel();
        let spawned = std::thread::Builder::new()
            .name("window thumbnail".into())
            .spawn(move || {
                let result = call();
                // Free before the answer: the caller may ask again at once.
                drop(running);
                let _ = sent.send(result);
            });
        if let Err(error) = spawned {
            tracing::warn!("no thread for a thumbnail: {error}");
            return None;
        }
        received.recv_timeout(patience).ok()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Instant;

    use super::*;

    const LONG: Duration = Duration::from_secs(10);

    /// F452: the frozen window is waited for once; the others are drawn,
    /// and it is drawn again when it wakes up.
    #[test]
    fn a_frozen_window_blocks_neither_the_others_nor_the_next_refresh() {
        let patient = Patient::default();
        let (frozen, other) = (SourceKey(1), SourceKey(2));
        let (wake, asleep) = channel::<()>();
        let blocked = patient.run(frozen, Duration::from_millis(20), move || {
            let _ = asleep.recv();
        });
        assert_eq!(blocked, None);

        let calls = Arc::new(AtomicU32::new(0));
        let start = Instant::now();
        for _ in 0..50 {
            let counted = Arc::clone(&calls);
            let again = patient.run(frozen, LONG, move || {
                counted.fetch_add(1, Ordering::Relaxed);
            });
            assert_eq!(again, None);
            assert_eq!(patient.run(other, LONG, || 7), Some(7));
        }
        assert!(start.elapsed() < LONG, "never waited for again");
        assert_eq!(calls.load(Ordering::Relaxed), 0, "no second thread");

        drop(wake);
        while lock(&patient.waiting).contains(&frozen) {
            assert!(start.elapsed() < LONG, "never freed");
            std::thread::yield_now();
        }
        assert_eq!(patient.run(frozen, LONG, || 8), Some(8));
    }

    #[test]
    fn a_call_that_panics_frees_its_source() {
        let patient = Patient::default();
        let source = SourceKey(1);
        let failed: Option<()> = patient.run(source, LONG, || panic!("drawing"));
        assert_eq!(failed, None);
        assert_eq!(patient.run(source, LONG, || 1), Some(1));
    }
}
