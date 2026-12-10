//! Memory read by the process itself: physical footprint
//! (`task_info(TASK_VM_INFO).phys_footprint`, the figure of Activity
//! Monitor's "Memory" column; on Apple Silicon it includes the Metal
//! textures), plus a sampler thread that keeps the peak.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

unsafe extern "C" {
    static mach_task_self_: u32;
    fn task_info(task: u32, flavor: i32, info: *mut i32, count: *mut u32) -> i32;
    fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
}

/// Asks every malloc zone to give its free pages back to the system;
/// returns the bytes released.
pub fn relief() -> usize {
    // SAFETY: a null zone means "all zones", goal 0 means "as much as
    // possible"; the call only returns free pages.
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) }
}

const TASK_VM_INFO: i32 = 22;
/// Offset of `phys_footprint` in `task_vm_info_data_t` (after 19 fields).
const PHYS_FOOTPRINT_OFFSET: usize = 144;
const RESIDENT_OFFSET: usize = 16;

fn read(offset: usize) -> u64 {
    let mut info = [0u32; 128];
    let mut count: u32 = info.len() as u32;
    // SAFETY: FFI read of our own task's VM info into a buffer larger than
    // the kernel structure; `count` bounds what the kernel writes.
    let kr = unsafe {
        task_info(
            mach_task_self_,
            TASK_VM_INFO,
            info.as_mut_ptr() as *mut i32,
            &mut count,
        )
    };
    if kr != 0 || (count as usize) * 4 < offset + 8 {
        return 0;
    }
    let bytes: Vec<u8> = info.iter().flat_map(|v| v.to_ne_bytes()).collect();
    u64::from_ne_bytes(bytes[offset..offset + 8].try_into().unwrap_or([0; 8]))
}

pub fn footprint() -> u64 {
    read(PHYS_FOOTPRINT_OFFSET)
}

/// Graphics-tagged part of the footprint (Metal textures, drawables).
pub fn graphics() -> u64 {
    read(272)
}

pub fn resident() -> u64 {
    read(RESIDENT_OFFSET)
}

pub fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1048576.0
}

/// Peak of the footprint, sampled every 5 ms on a thread of its own.
#[derive(Clone)]
pub struct Peak {
    peak: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl Peak {
    pub fn start() -> Self {
        let peak = Arc::new(AtomicU64::new(footprint()));
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (peak.clone(), stop.clone());
        std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                p.fetch_max(footprint(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        Self { peak, stop }
    }

    pub fn reset(&self) {
        self.peak.store(footprint(), Ordering::Relaxed);
    }

    pub fn get(&self) -> u64 {
        self.peak.load(Ordering::Relaxed)
    }
}

impl Drop for Peak {
    fn drop(&mut self) {
        if Arc::strong_count(&self.stop) == 2 {
            self.stop.store(true, Ordering::Relaxed);
        }
    }
}

/// Timestamped line: seconds since start, footprint, label.
pub fn log(t0: Instant, label: &str) -> u64 {
    let f = footprint();
    println!(
        "t={:7.3}s mem={:7.1}Mo rss={:7.1}Mo gfx={:7.1}Mo {label}",
        t0.elapsed().as_secs_f64(),
        mb(f),
        mb(resident()),
        mb(graphics())
    );
    f
}
