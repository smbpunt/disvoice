//! Allocator of the test binary: the one of the system, which counts what a
//! thread allocates and frees while asked to. An audio callback must do
//! neither.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    /// Calls so far; `None` when this thread does not count.
    static CALLS: Cell<Option<usize>> = const { Cell::new(None) };
}

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

// SAFETY: each call goes unchanged to the allocator of the system, which keeps
// the contract; the counter is a `Cell` without destructor, which allocates
// nothing itself.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        // SAFETY: contract of the caller.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count();
        // SAFETY: contract of the caller.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        // SAFETY: contract of the caller.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

fn count() {
    // Thread ending: nothing to count.
    let _ = CALLS.try_with(|calls| calls.set(calls.get().map(|calls| calls + 1)));
}

/// Runs `body`; returns how many times this thread allocated or freed
/// memory meanwhile.
pub(crate) fn allocations(body: impl FnOnce()) -> usize {
    CALLS.set(Some(0));
    body();
    CALLS.take().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_thread_allocates_and_frees_is_counted() {
        assert_eq!(allocations(|| {}), 0);
        let counted = allocations(|| drop(std::hint::black_box(Box::new(1))));
        assert_eq!(counted, 2);
    }
}
