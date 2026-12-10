//! Exclusive access without lock or wait, for a system callback that
//! only receives a shared reference (`&self`) but must write: if another
//! call is already inside, the second one gives up instead of waiting.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, Ordering};

/// Value writable by only one call at a time.
pub(crate) struct Exclusive<T> {
    busy: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: `value` is only reached in `try_with`, after taking
// `busy` through an atomic exchange: at most one thread accesses it at a time, and
// Acquire/Release ordering publishes its writes to the next. `T: Send` is
// therefore enough, as for a `Mutex<T>`.
unsafe impl<T: Send> Sync for Exclusive<T> {}

impl<T> Exclusive<T> {
    pub(crate) fn new(value: T) -> Self {
        Self {
            busy: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    /// Calls `body` with the value, unless another call already holds
    /// it: then returns `None` without waiting.
    pub(crate) fn try_with<R>(&self, body: impl FnOnce(&mut T) -> R) -> Option<R> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return None;
        }
        /// Returns control even if `body` panics.
        struct Release<'a>(&'a AtomicBool);
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _release = Release(&self.busy);
        // SAFETY: `busy` is ours until `_release`'s `Drop`; no
        // other reference to `value` exists during `body`.
        Some(body(unsafe { &mut *self.value.get() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_caller_gives_up_instead_of_waiting() {
        let cell = Exclusive::new(0u32);
        assert_eq!(cell.try_with(|value| *value += 1), Some(()));
        let nested = cell.try_with(|value| {
            *value += 1;
            cell.try_with(|inner| *inner += 100)
        });
        assert_eq!(nested, Some(None));
        assert_eq!(cell.try_with(|value| *value), Some(2));
    }

    #[test]
    fn a_panic_releases_the_value() {
        let cell = Exclusive::new(0u32);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            cell.try_with(|_| panic!("callback"))
        }));
        assert!(result.is_err());
        assert_eq!(cell.try_with(|value| *value), Some(0));
    }
}
