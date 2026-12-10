//! Optional allocator (environment `T75_ALLOC=mmap`): blocks of 256 KiB
//! and more are mapped and unmapped directly, so a freed image buffer goes
//! back to the system at once. macOS malloc keeps freed large and medium
//! blocks (counted in the footprint) for reuse.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, Ordering};

pub struct MaybeMmap {
    pub on: AtomicBool,
}

const THRESHOLD: usize = 256 * 1024;

unsafe extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(addr: *mut u8, len: usize) -> i32;
}

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const MAP_PRIVATE: i32 = 2;
const MAP_ANON: i32 = 0x1000;

impl MaybeMmap {
    fn big(&self, layout: &Layout) -> bool {
        self.on.load(Ordering::Relaxed) && layout.size() >= THRESHOLD && layout.align() <= 16384
    }
}

// SAFETY: big blocks come from `mmap` (page aligned, zero filled) and are
// returned with `munmap` of the same length; the choice depends only on
// the layout size and a flag set once at the start of `main`, before any
// big allocation, so `alloc` and `dealloc` always agree.
unsafe impl GlobalAlloc for MaybeMmap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if self.big(&layout) {
            let p = unsafe {
                mmap(
                    std::ptr::null_mut(),
                    layout.size(),
                    PROT_READ | PROT_WRITE,
                    MAP_PRIVATE | MAP_ANON,
                    -1,
                    0,
                )
            };
            if p as isize == -1 {
                return std::ptr::null_mut();
            }
            p
        } else {
            unsafe { System.alloc(layout) }
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if self.big(&layout) {
            unsafe {
                munmap(ptr, layout.size());
            }
        } else {
            unsafe { System.dealloc(ptr, layout) }
        }
    }
}
