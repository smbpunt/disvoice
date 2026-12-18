//! Memory read by the process itself (`task_info(TASK_VM_INFO)`):
//! physical footprint (Activity Monitor's "Memory" column; on Apple
//! Silicon it includes the Metal textures) and resident size, plus a
//! sampler thread that keeps the peak of both.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

unsafe extern "C" {
    static mach_task_self_: u32;
    fn task_info(task: u32, flavor: i32, info: *mut i32, count: *mut u32) -> i32;
}

const TASK_VM_INFO: i32 = 22;
/// Offset of `phys_footprint` in `task_vm_info_data_t`.
const PHYS_FOOTPRINT_OFFSET: usize = 144;
/// Offset of `resident_size`.
const RESIDENT_OFFSET: usize = 16;

fn read(offset: usize) -> u64 {
    let mut info = [0u32; 128];
    let mut count: u32 = info.len() as u32;
    // SAFETY: FFI read of our own task's VM info into a buffer larger
    // than the kernel structure; `count` bounds what the kernel writes.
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
    let low = u64::from(info[offset / 4]);
    let high = u64::from(info[offset / 4 + 1]);
    low | (high << 32)
}

pub fn footprint() -> u64 {
    read(PHYS_FOOTPRINT_OFFSET)
}

pub fn resident() -> u64 {
    read(RESIDENT_OFFSET)
}

pub fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1_048_576.0
}

/// Peaks of the footprint and of the resident size, sampled every 5 ms.
#[derive(Clone)]
pub struct Peak {
    footprint: Arc<AtomicU64>,
    resident: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
}

impl Peak {
    pub fn start() -> Self {
        let peak = Self {
            footprint: Arc::new(AtomicU64::new(footprint())),
            resident: Arc::new(AtomicU64::new(resident())),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let sampler = peak.clone();
        std::thread::spawn(move || {
            while !sampler.stop.load(Ordering::Relaxed) {
                sampler.footprint.fetch_max(footprint(), Ordering::Relaxed);
                sampler.resident.fetch_max(resident(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(5));
            }
        });
        peak
    }

    pub fn reset(&self) {
        self.footprint.store(footprint(), Ordering::Relaxed);
        self.resident.store(resident(), Ordering::Relaxed);
    }

    /// (footprint, resident) peaks since the last reset.
    pub fn get(&self) -> (u64, u64) {
        (
            self.footprint.load(Ordering::Relaxed),
            self.resident.load(Ordering::Relaxed),
        )
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Memory now: (footprint, resident).
pub fn now() -> (u64, u64) {
    (footprint(), resident())
}
