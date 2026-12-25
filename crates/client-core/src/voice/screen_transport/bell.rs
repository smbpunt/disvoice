//! Wakes the encoding threads of an outgoing video, which are not Tokio
//! tasks: a new captured image, a version that is wanted or a key frame asked
//! for must not wait for the next poll (F468).

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

/// Counts what happened, so that nothing that happens between a look and the
/// wait that follows is missed.
#[derive(Debug, Default)]
pub(crate) struct Bell {
    rings: Mutex<u64>,
    rung: Condvar,
}

impl Bell {
    /// Something changed: every waiting thread looks again. The lock is held
    /// for one addition: callable from a Tokio task or a capture callback.
    pub(crate) fn ring(&self) {
        *self.rings.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.rung.notify_all();
    }

    /// Rings so far, to read before looking at what changed.
    pub(crate) fn rings(&self) -> u64 {
        *self.rings.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until it has rung since `seen`, or for `limit` at most.
    pub(crate) fn wait(&self, seen: u64, limit: Option<Duration>) {
        let rings = self.rings.lock().unwrap_or_else(PoisonError::into_inner);
        let still = |rings: &mut u64| *rings == seen;
        match limit {
            Some(limit) => drop(self.rung.wait_timeout_while(rings, limit, still)),
            None => drop(self.rung.wait_while(rings, still)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use super::*;

    #[test]
    fn a_ring_wakes_the_wait_even_when_it_came_first() {
        let bell = Arc::new(Bell::default());
        let seen = bell.rings();
        bell.ring();
        // Already rung: no wait at all, this would last forever otherwise.
        bell.wait(seen, None);

        let seen = bell.rings();
        let ringer = Arc::clone(&bell);
        let thread = std::thread::spawn(move || ringer.ring());
        bell.wait(seen, None);
        thread.join().unwrap();

        let start = Instant::now();
        bell.wait(bell.rings(), Some(Duration::from_millis(20)));
        assert!(start.elapsed() >= Duration::from_millis(20));
    }
}
